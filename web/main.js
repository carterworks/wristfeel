(function () {
  "use strict";

  const W = window.RISTAR_WEB;
  const params = new URLSearchParams(location.search);
  const framesParam = params.get("frames");
  const testMode = framesParam !== null;
  const frameLimit = testMode ? (Number(framesParam) || 0) : 0;
  const wantHash = testMode && params.get("hash") !== null && params.get("hash") !== "0";
  const romUrl = params.get("rom");
  const movieUrl = params.get("movie");

  const picker = document.getElementById("picker");
  const stage = document.getElementById("stage");
  const testSection = document.getElementById("test");
  const result = document.getElementById("result");
  const screen = document.getElementById("screen");
  const fpsLabel = document.getElementById("fps");
  const frameLabel = document.getElementById("frame");
  const padLabel = document.getElementById("pad");
  const status = document.getElementById("rom-status");
  const fileInput = document.getElementById("file");
  const drop = document.getElementById("drop");
  const stopButton = document.getElementById("stop");
  const screenWrap = document.getElementById("screen-wrap");
  const savedPanel = document.getElementById("saved");
  const playButton = document.getElementById("play");
  const forgetButton = document.getElementById("forget");
  const savedRomUrl = new URL("saved/rom", location.href).href;

  function fitScreen() {
    const width = screenWrap.clientWidth || W.SCREEN_W;
    const height = Math.max(W.SCREEN_H, window.innerHeight * 0.72);
    const scale = Math.max(1, Math.floor(Math.min(width / W.SCREEN_W, height / W.SCREEN_H)));
    screen.style.width = W.SCREEN_W * scale + "px";
    screen.style.height = W.SCREEN_H * scale + "px";
  }
  window.addEventListener("resize", fitScreen);
  fitScreen();

  window.__testState = {
    done: false,
    line: null,
    error: null,
    running: false,
    testMode: testMode,
    progress: [],
    frameLimit: frameLimit,
  };

  function setStatus(text, kind) {
    status.textContent = text;
    status.className = "status" + (kind ? " " + kind : "");
  }

  let control;
  let pixels;
  let audioRing;
  try {
    const controlBuffer = new SharedArrayBuffer(W.CONTROL_INTS * 4);
    const pixelBuffer = new SharedArrayBuffer(W.SCREEN_W * W.SCREEN_H * 4);
    control = new Int32Array(controlBuffer);
    pixels = new Uint32Array(pixelBuffer);
    audioRing = new SharedArrayBuffer(W.AUDIO_RING_FRAMES * 4);
    window.__control = control;
    window.__pixels = pixels;
  } catch (error) {
    setStatus("This browser does not let the page use shared memory, which the game needs. " +
      "If this message stays after a reload, try another browser, outside private browsing.",
      "bad");
    window.__testState.error = String(error);
    window.__testState.done = true;
    return;
  }

  const ctx = screen.getContext("2d", { alpha: false });
  const imageData = ctx.createImageData(W.SCREEN_W, W.SCREEN_H);
  const rgba = imageData.data;

  let worker = null;
  let starting = false;
  let sound = null;
  let running = false;
  let lastFrame = -1;
  let movieText = null;
  let keyMask = 0;
  let gamepadMask = 0;
  let drawCount = 0;
  let fpsMark = performance.now();
  let fpsValue = 0;

  function createWorker() {
    if (worker) worker.terminate();
    worker = new Worker("worker.js");
    starting = false;
    running = false;
    lastFrame = -1;
    keyMask = 0;
    for (let i = 0; i < W.CONTROL_INTS; i++) Atomics.store(control, i, 0);
    worker.onmessage = onWorkerMessage;
    worker.onerror = (event) => {
      setStatus("Worker error: " + event.message, "bad");
      console.error(event.message);
      window.__testState.error = String(event.message);
      window.__testState.done = true;
    };
    worker.postMessage({ type: "init", control: control.buffer, pixels: pixels.buffer,
      audio: audioRing });
    showSoundState();
  }

  function sendStart(buffer) {
    const job = {
      type: "start",
      rom: buffer,
      frames: frameLimit,
      hash: wantHash,
      pacing: !testMode,
      movieText: movieText,
    };
    window.__testState.running = true;
    worker.postMessage(job, [buffer]);
  }

  function hex(bytes) {
    let text = "";
    for (const byte of new Uint8Array(bytes)) text += byte.toString(16).padStart(2, "0");
    return text;
  }

  async function describeRom(buffer) {
    const size = buffer.byteLength;
    let sha = "";
    try {
      sha = hex(await crypto.subtle.digest("SHA-1", buffer));
    } catch (error) {
    }
    if (size === W.ROM_SIZE && sha === W.ROM_SHA1) {
      return { ok: true, message: "This is the right ROM." };
    }
    return { ok: false, message: "This is not the ROM the game is made from: Ristar (USA, " +
      "Europe) (August 1994), 2,097,152 bytes, SHA-1 " + W.ROM_SHA1 + ". Your file has " +
      size.toLocaleString("en") + " bytes and SHA-1 " + (sha || "unavailable") + "." };
  }

  async function startGame(buffer, origin) {
    if (running || starting) return;
    starting = true;
    startSound();
    setStatus("Checking " + (origin || "ROM") + "...", "");
    const check = await describeRom(buffer);
    setStatus(check.message, check.ok ? "good" : "bad");
    if (!check.ok) {
      starting = false;
      window.__testState.error = check.message;
      window.__testState.done = true;
      return;
    }
    if (!testMode) await saveRom(buffer);
    sendStart(buffer);
  }

  async function savedRom() {
    try {
      return await caches.match(savedRomUrl);
    } catch (error) {
      return undefined;
    }
  }

  async function saveRom(buffer) {
    try {
      const saved = await caches.open(W.SAVED_GAME);
      await saved.put(savedRomUrl, new Response(buffer));
    } catch (error) {
      console.warn("the ROM could not be saved for the next visit: " + error);
    }
  }

  async function showSaved() {
    savedPanel.hidden = !(await savedRom());
  }

  async function playSaved() {
    startSound();
    const rom = await savedRom();
    if (rom) await startGame(await rom.arrayBuffer(), "saved ROM");
    else await showSaved();
  }

  async function forgetSaved() {
    await caches.delete(W.SAVED_GAME);
    await showSaved();
    setStatus("The ROM and the translated game are deleted from this browser.", "");
  }

  // Browsers let a page make sound only after a click or a key press, so this runs at
  // every one of them until the context is running.
  function startSound() {
    if (testMode) return;
    if (sound) {
      if (sound.state === "suspended") sound.resume().catch(() => {});
      return;
    }
    if (!window.AudioContext) return;
    sound = new AudioContext({ sampleRate: W.AUDIO_RATE, latencyHint: "interactive" });
    sound.onstatechange = showSoundState;
    sound.audioWorklet.addModule("audio.js").then(() => {
      const node = new AudioWorkletNode(sound, "ristar-sound", {
        numberOfInputs: 0,
        outputChannelCount: [2],
        processorOptions: {
          control: control.buffer,
          audio: audioRing,
          layout: { READ: W.AUDIO_READ, WRITE: W.AUDIO_WRITE,
            RING_FRAMES: W.AUDIO_RING_FRAMES, TARGET_FRAMES: W.AUDIO_TARGET_FRAMES },
        },
      });
      node.connect(sound.destination);
      sound.ready = true;
      showSoundState();
    }).catch((error) => console.error("no sound: " + error));
  }

  // The game paces itself by the sound queue only while something drains it.
  function showSoundState() {
    const on = sound !== null && sound.ready === true && sound.state === "running";
    Atomics.store(control, W.AUDIO_ON, on ? 1 : 0);
  }

  async function loadFile(file) {
    if (!file) return;
    await startGame(await file.arrayBuffer(), file.name);
  }

  function draw() {
    const source = pixels;
    for (let i = 0, j = 0; i < source.length; i++, j += 4) {
      const pixel = source[i];
      rgba[j] = (pixel >>> 16) & 0xff;
      rgba[j + 1] = (pixel >>> 8) & 0xff;
      rgba[j + 2] = pixel & 0xff;
      rgba[j + 3] = 255;
    }
    ctx.putImageData(imageData, 0, 0);
    const pad = Atomics.load(control, W.LAST_PAD);
    padLabel.textContent = "pad " + pad.toString(16).toUpperCase().padStart(2, "0");
  }

  function countFrame() {
    drawCount++;
    const now = performance.now();
    if (now - fpsMark >= 500) {
      fpsValue = drawCount * 1000 / (now - fpsMark);
      fpsLabel.textContent = fpsValue.toFixed(1) + " fps";
      drawCount = 0;
      fpsMark = now;
    }
  }

  function tick() {
    requestAnimationFrame(tick);
    readGamepads();
    const frame = Atomics.load(control, W.FRAME);
    if (frame === lastFrame) return;
    lastFrame = frame;
    draw();
    frameLabel.textContent = "frame " + Math.max(0, frame - 1);
    countFrame();
  }
  requestAnimationFrame(tick);

  function onWorkerMessage(event) {
    const message = event.data;
    if (message.type === "log") {
      const text = String(message.text);
      if (/TRAP|UNKNOWN|Aborted|failed/i.test(text)) {
        console.error(text);
        setStatus(text, "bad");
      } else {
        console.log(text);
      }
      return;
    }
    if (message.type === "progress") {
      window.__testState.progress.push(message.text);
      setStatus(message.text, "");
      return;
    }
    if (message.type === "started") {
      running = true;
      starting = false;
      window.__testState.running = true;
      stage.hidden = false;
      picker.hidden = true;
      fitScreen();
      return;
    }
    if (message.type === "done") {
      running = false;
      window.__testState.running = false;
      window.__testState.done = true;
      window.__testState.line = message.line;
      draw();
      frameLabel.textContent = "frame " + (frameLimit ? Math.max(0, frameLimit - 1) : Math.max(0, Atomics.load(control, W.FRAME) - 1));
      result.textContent = message.line;
      testSection.hidden = false;
      console.log(message.line);
      return;
    }
    if (message.type === "stopped" || message.type === "finished") {
      running = false;
      window.__testState.running = false;
      if (message.type === "finished") {
        window.__testState.done = true;
        result.textContent = "finished " + frameLimit + " frames";
        testSection.hidden = false;
        return;
      }
      stage.hidden = true;
      picker.hidden = false;
      testSection.hidden = true;
      result.textContent = "";
      setStatus("Game stopped. Choose a ROM to play again.", "");
      createWorker();
      showSaved();
      return;
    }
    if (message.type === "error") {
      running = false;
      starting = false;
      window.__testState.running = false;
      window.__testState.done = true;
      window.__testState.error = message.message;
      setStatus(message.message, "bad");
      console.error(message.message);
    }
  }

  function stopGame() {
    if (!running) return;
    Atomics.store(control, W.PAUSE, 0);
    Atomics.store(control, W.STOP, 1);
    Atomics.notify(control, W.PAUSE);
    Atomics.notify(control, W.WAKE);
  }

  function setPad() {
    Atomics.store(control, W.PAD, keyMask | gamepadMask);
  }

  function readGamepads() {
    let mask = 0;
    for (const pad of navigator.getGamepads ? navigator.getGamepads() : []) {
      if (!pad || !pad.connected || pad.mapping !== "standard") continue;
      for (const [index, button] of W.GAMEPAD_BUTTONS)
        if (pad.buttons[index]?.pressed) mask |= button;
      const [x, y] = pad.axes;
      if (x < -W.GAMEPAD_DEAD_ZONE) mask |= W.PAD_LEFT;
      if (x > W.GAMEPAD_DEAD_ZONE) mask |= W.PAD_RIGHT;
      if (y < -W.GAMEPAD_DEAD_ZONE) mask |= W.PAD_UP;
      if (y > W.GAMEPAD_DEAD_ZONE) mask |= W.PAD_DOWN;
    }
    if (mask === gamepadMask) return;
    gamepadMask = mask;
    setPad();
  }

  function toggleFullscreen() {
    if (document.fullscreenElement) document.exitFullscreen();
    else if (screen.requestFullscreen) screen.requestFullscreen();
  }

  window.addEventListener("keydown", (event) => {
    if (running) startSound();
    if (event.code === "Escape") {
      if (running) stopGame();
      return;
    }
    if (event.code === "F11" || (event.code === "Enter" && event.altKey)) {
      event.preventDefault();
      toggleFullscreen();
      return;
    }
    if (!running) return;
    const button = W.KEY_BUTTONS[event.code];
    if (button === undefined) return;
    event.preventDefault();
    if (!event.repeat) {
      keyMask |= button;
      setPad();
    }
  });

  window.addEventListener("keyup", (event) => {
    const button = W.KEY_BUTTONS[event.code];
    if (button === undefined) return;
    event.preventDefault();
    keyMask &= ~button;
    setPad();
  });

  window.addEventListener("blur", () => {
    keyMask = 0;
    setPad();
  });

  document.addEventListener("visibilitychange", () => {
    Atomics.store(control, W.PAUSE, document.hidden ? 1 : 0);
    Atomics.notify(control, W.PAUSE);
  });

  fileInput.addEventListener("change", () => loadFile(fileInput.files[0]));
  drop.addEventListener("dragover", (event) => {
    event.preventDefault();
    drop.classList.add("over");
  });
  drop.addEventListener("dragleave", () => drop.classList.remove("over"));
  drop.addEventListener("drop", (event) => {
    event.preventDefault();
    drop.classList.remove("over");
    loadFile(event.dataTransfer.files[0]);
  });
  stopButton.addEventListener("click", stopGame);
  playButton.addEventListener("click", playSaved);
  forgetButton.addEventListener("click", forgetSaved);
  screen.addEventListener("click", startSound);

  window.__stats = () => ({
    frame: Atomics.load(control, W.FRAME),
    pad: Atomics.load(control, W.LAST_PAD),
    running: running,
    fps: fpsValue,
    sound: Atomics.load(control, W.AUDIO_ON) === 1,
    soundPlayed: Atomics.load(control, W.AUDIO_READ),
    soundQueued: (Atomics.load(control, W.AUDIO_WRITE) - Atomics.load(control, W.AUDIO_READ)) | 0,
    loudest: new Int16Array(audioRing).reduce((peak, sample) => Math.max(peak, Math.abs(sample)), 0),
  });
  window.__lastPad = () => Atomics.load(control, W.LAST_PAD);

  if (romUrl) {
    (async () => {
      try {
        if (movieUrl) {
          const movie = await fetch(movieUrl, { cache: "no-store" });
          if (!movie.ok) throw new Error("movie HTTP " + movie.status);
          movieText = await movie.text();
        }
        const rom = await fetch(romUrl, { cache: "no-store" });
        if (!rom.ok) throw new Error("ROM HTTP " + rom.status);
        await startGame(await rom.arrayBuffer(), romUrl);
      } catch (error) {
        setStatus("Cannot load the test ROM: " + error, "bad");
        window.__testState.error = String(error);
        window.__testState.done = true;
      }
    })();
  }

  createWorker();
  if (!testMode) showSaved();
})();
