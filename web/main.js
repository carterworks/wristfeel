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
    frameLimit: frameLimit,
  };

  function setStatus(text, kind) {
    status.textContent = text;
    status.className = "status" + (kind ? " " + kind : "");
  }

  let control;
  let pixels;
  try {
    const controlBuffer = new SharedArrayBuffer(W.CONTROL_INTS * 4);
    const pixelBuffer = new SharedArrayBuffer(W.SCREEN_W * W.SCREEN_H * 4);
    control = new Int32Array(controlBuffer);
    pixels = new Uint32Array(pixelBuffer);
    window.__control = control;
    window.__pixels = pixels;
  } catch (error) {
    setStatus("SharedArrayBuffer is unavailable. Serve this page with the COOP and " +
      "COEP headers, for example with ./dev web-serve.", "bad");
    window.__testState.error = String(error);
    window.__testState.done = true;
    return;
  }

  const ctx = screen.getContext("2d", { alpha: false });
  const imageData = ctx.createImageData(W.SCREEN_W, W.SCREEN_H);
  const rgba = imageData.data;

  let worker = null;
  let moduleReady = false;
  let pendingStart = null;
  let running = false;
  let lastFrame = -1;
  let movieText = null;
  let keyMask = 0;
  let drawCount = 0;
  let fpsMark = performance.now();
  let fpsValue = 0;

  function createWorker() {
    if (worker) worker.terminate();
    worker = new Worker("worker.js");
    moduleReady = false;
    pendingStart = null;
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
    worker.postMessage({ type: "init", control: control.buffer, pixels: pixels.buffer });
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
    if (moduleReady) worker.postMessage(job, [buffer]);
    else pendingStart = job;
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
      return { ok: true, message: "ROM matches the known Ristar (USA, Europe, August 1994) " +
        "dump: 2,097,152 bytes, SHA-1 verified." };
    }
    return { ok: false, message: "This file is " + size + " bytes with SHA-1 " +
      (sha || "unavailable") + " (expected 2,097,152 bytes and " + W.ROM_SHA1 +
      "). Starting anyway; a different dump may not run correctly." };
  }

  async function startGame(buffer, origin) {
    if (running) return;
    picker.hidden = false;
    stage.hidden = false;
    setStatus("Checking " + (origin || "ROM") + "...", "");
    const check = await describeRom(buffer);
    setStatus(check.message, check.ok ? "good" : "bad");
    if (testMode) picker.hidden = true;
    sendStart(buffer);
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
    if (message.type === "loaded") {
      moduleReady = true;
      if (pendingStart) {
        const job = pendingStart;
        pendingStart = null;
        worker.postMessage(job, [job.rom]);
      }
      return;
    }
    if (message.type === "started") {
      running = true;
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
      return;
    }
    if (message.type === "error") {
      running = false;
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
    Atomics.store(control, W.PAD, keyMask);
    Atomics.notify(control, W.PAD);
  }

  function toggleFullscreen() {
    if (document.fullscreenElement) document.exitFullscreen();
    else if (screen.requestFullscreen) screen.requestFullscreen();
  }

  window.addEventListener("keydown", (event) => {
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

  window.__stats = () => ({
    frame: Atomics.load(control, W.FRAME),
    pad: Atomics.load(control, W.LAST_PAD),
    running: running,
    fps: fpsValue,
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
})();
