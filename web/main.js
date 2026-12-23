// Plays the game of the launcher: files, the saved copy, the worker, sound, gamepads and the game's screen.
import { openLauncher } from "./launcher.js";

const W = window.RISTAR_WEB;
const params = new URLSearchParams(location.search);
const framesParam = params.get("frames");
const testMode = framesParam !== null;
const frameLimit = testMode ? (Number(framesParam) || 0) : 0;
const wantHash = testMode && params.get("hash") !== null && params.get("hash") !== "0";
const romUrl = params.get("rom");
const movieUrl = params.get("movie");
const savedRomUrl = new URL("saved/rom", location.href).href;
const screen = document.getElementById("screen");
const fileInput = document.getElementById("file");

window.__testState = {
  done: false,
  line: null,
  error: null,
  running: false,
  testMode: testMode,
  progress: [],
  frameLimit: frameLimit,
};

let control;
let pixels;
let audioRing;
let worker = null;
let starting = false;
let running = false;
let startedAt = 0;
let shownSeconds = 0;
let sound = null;
let lastFrame = -1;
let movieText = null;
let keyMask = 0;
let gamepadMask = 0;
let drawCount = 0;
let fpsMark = performance.now();
let fpsValue = 0;

const ctx = screen.getContext("2d", { alpha: false });
const imageData = ctx.createImageData(W.SCREEN_W, W.SCREEN_H);
const rgba = imageData.data;

function fail(message) {
  running = false;
  starting = false;
  console.error(message);
  Object.assign(window.__testState, { running: false, done: true, error: message });
}

const tell = await openLauncher((request) => PERFORM[request]?.()).catch((error) => {
  document.body.classList.add("broken");
  document.getElementById("rom-status").textContent = "This browser cannot show the page: " + error.message;
  fail(String(error));
  throw error;
});

const PERFORM = {
  choose: () => fileInput.click(),
  play: playSaved,
  forget: forgetSaved,
  stop: stopGame,
  fullscreen: toggleFullscreen,
};

function complain(message) {
  fail(message);
  tell("problem", 0, message);
}

function shareMemory() {
  try {
    control = new Int32Array(new SharedArrayBuffer(W.CONTROL_INTS * 4));
    pixels = new Uint32Array(new SharedArrayBuffer(W.SCREEN_W * W.SCREEN_H * 4));
    audioRing = new SharedArrayBuffer(W.AUDIO_RING_FRAMES * 4);
    window.__control = control;
    window.__pixels = pixels;
    return true;
  } catch (error) {
    complain("This browser does not let the page use shared memory, which the game needs. " +
      "If this message stays after a reload, try another browser, outside private browsing.");
    return false;
  }
}

function createWorker() {
  if (worker) worker.terminate();
  worker = new Worker("worker.js");
  starting = false;
  running = false;
  lastFrame = -1;
  keyMask = 0;
  for (let i = 0; i < W.CONTROL_INTS; i++) Atomics.store(control, i, 0);
  worker.onmessage = onWorkerMessage;
  worker.onerror = (event) => complain("Worker error: " + event.message);
  worker.postMessage({ type: "init", control: control.buffer, pixels: pixels.buffer, audio: audioRing });
  showSoundState();
}

function hex(bytes) {
  let text = "";
  for (const byte of new Uint8Array(bytes)) text += byte.toString(16).padStart(2, "0");
  return text;
}

async function startGame(file) {
  if (running || starting) return;
  starting = true;
  startSound();
  startedAt = performance.now();
  shownSeconds = 0;
  // Only a file of the right size is read: another one may be larger than the memory.
  const rom = file.size === W.ROM_SIZE ? await file.arrayBuffer() : null;
  const sha1 = rom ? hex(await crypto.subtle.digest("SHA-1", rom)) : "";
  if (!tell("file", file.size, sha1)) {
    fail(document.getElementById("rom-status").textContent);
    return;
  }
  if (!testMode) await saveRom(rom);
  window.__testState.running = true;
  worker.postMessage({
    type: "start",
    rom: rom,
    frames: frameLimit,
    hash: wantHash,
    pacing: !testMode,
    movieText: movieText,
  }, [rom]);
}

async function savedRom() {
  try {
    return await caches.match(savedRomUrl);
  } catch (error) {
    return undefined;
  }
}

async function saveRom(rom) {
  try {
    const saved = await caches.open(W.SAVED_GAME);
    await saved.put(savedRomUrl, new Response(rom));
  } catch (error) {
    console.warn("the ROM could not be saved for the next visit: " + error);
  }
}

async function idle(message) {
  tell("idle", (await savedRom()) ? 1 : 0, message);
}

async function playSaved() {
  startSound();
  const rom = await savedRom();
  if (rom) await startGame(await rom.blob());
  else await idle("The saved ROM is gone.");
}

async function forgetSaved() {
  await caches.delete(W.SAVED_GAME);
  await idle("The ROM and the translated game are deleted from this browser.");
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
}

function countFrame() {
  drawCount++;
  const now = performance.now();
  if (now - fpsMark >= 500) {
    fpsValue = drawCount * 1000 / (now - fpsMark);
    tell("frame rate", 0, fpsValue.toFixed(1) + " fps");
    drawCount = 0;
    fpsMark = now;
  }
}

function tick() {
  requestAnimationFrame(tick);
  readGamepads();
  const seconds = Math.floor((performance.now() - startedAt) / 1000);
  if (starting && seconds !== shownSeconds) {
    shownSeconds = seconds;
    tell("seconds", seconds);
  }
  const frame = Atomics.load(control, W.FRAME);
  if (frame === lastFrame) return;
  lastFrame = frame;
  draw();
  if (running) countFrame();
}

function onWorkerMessage(event) {
  const message = event.data;
  if (message.type === "log") {
    const text = String(message.text);
    if (/TRAP|UNKNOWN|Aborted|failed/i.test(text)) {
      console.error(text);
      tell("problem", 0, text);
    } else {
      console.log(text);
    }
  } else if (message.type === "progress") {
    window.__testState.progress.push(message.text);
    tell("progress", 0, message.text);
  } else if (message.type === "started") {
    running = true;
    starting = false;
    window.__testState.running = true;
    tell("playing");
  } else if (message.type === "done") {
    running = false;
    Object.assign(window.__testState, { running: false, done: true, line: message.line });
    draw();
    console.log(message.line);
  } else if (message.type === "stopped") {
    createWorker();
    window.__testState.running = false;
    idle("");
  } else if (message.type === "error") {
    complain(message.message);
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

function listen() {
  window.addEventListener("keydown", (event) => {
    if (running) startSound();
    if (event.code === "Escape") {
      stopGame();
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
    if (button === undefined || !running) return;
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
  fileInput.addEventListener("change", () => {
    const file = fileInput.files[0];
    // Emptied, it also notices when the same file is chosen again.
    fileInput.value = "";
    if (file) startGame(file);
  });
  document.addEventListener("dragover", (event) => {
    event.preventDefault();
    document.body.classList.add("over");
  });
  document.addEventListener("dragleave", () => document.body.classList.remove("over"));
  document.addEventListener("drop", (event) => {
    event.preventDefault();
    document.body.classList.remove("over");
    const file = event.dataTransfer.files[0];
    if (file) startGame(file);
  });
  window.addEventListener("pointerdown", () => running && startSound());
}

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

async function fetched(url) {
  const answer = await fetch(url, { cache: "no-store" });
  if (!answer.ok) throw new Error(url + ": HTTP " + answer.status);
  return answer.blob();
}

if (shareMemory()) {
  createWorker();
  listen();
  requestAnimationFrame(tick);
  if (!testMode) await idle("");
  if (romUrl) {
    try {
      if (movieUrl) movieText = await (await fetched(movieUrl)).text();
      await startGame(await fetched(romUrl));
    } catch (error) {
      complain("Cannot load the test ROM: " + error);
    }
  }
}
