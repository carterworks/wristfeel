importScripts("shared.js");
importScripts("version.js");
importScripts("ristar-web.js");

const W = self.RISTAR_WEB;
const GAME_MODULE = "ristar-game.wasm";
const TRANSLATED = 0;
const FRAME_MS = 1000 * 1000 / 59920;
const MOVIE_BUTTONS = {
  U: W.PAD_UP, D: W.PAD_DOWN, L: W.PAD_LEFT, R: W.PAD_RIGHT,
  A: W.PAD_A, B: W.PAD_B, C: W.PAD_C, S: W.PAD_START,
};

let control = null;
let pixels = null;
let audio = null;
let audioLevel = W.AUDIO_TARGET_FRAMES;
let Module = null;
let pacing = true;
let frameLimit = 0;
let wantHash = false;
let movieEvents = null;
let nextDeadline = 0;

self.onmessage = (event) => {
  const message = event.data;
  if (message.type === "init") {
    control = new Int32Array(message.control);
    pixels = new Uint32Array(message.pixels);
    audio = new Int16Array(message.audio);
  } else if (message.type === "start") {
    prepare(message);
  }
};

function progress(text) {
  postMessage({ type: "progress", text });
}

async function prepare(message) {
  try {
    const game = await gameModule(new Uint8Array(message.rom));
    progress("Starting the game...");
    await boot(game);
  } catch (error) {
    postMessage({ type: "error", message: String(error.message || error) });
    return;
  }
  start(message);
}

// The translator's id is part of the name, so a new translator never runs an old module.
function savedModuleUrl() {
  return new URL("saved/game-" + self.RISTAR_TRANSLATOR_ID + ".wasm", self.location.href).href;
}

async function openSaved() {
  try {
    return await caches.open(W.SAVED_GAME);
  } catch (error) {
    console.warn("no saved games in this browser: " + error);
    return null;
  }
}

async function gameModule(rom) {
  const url = savedModuleUrl();
  const saved = await openSaved();
  const hit = saved && await saved.match(url);
  if (hit) {
    progress("Loading the game saved in this browser...");
    return hit.arrayBuffer();
  }
  progress("Translating the ROM to WebAssembly. This takes some seconds, the first time only...");
  const started = performance.now();
  const game = await translate(rom);
  console.log("translated in " + ((performance.now() - started) / 1000).toFixed(2) + " s");
  if (saved) await saveModule(saved, url, game);
  return game;
}

async function saveModule(saved, url, game) {
  try {
    for (const request of await saved.keys())
      if (request.url.includes("/saved/game-")) await saved.delete(request);
    await saved.put(url, new Response(game, { headers: { "Content-Type": "application/wasm" } }));
  } catch (error) {
    console.warn("the game could not be saved for the next visit: " + error);
  }
}

async function translate(rom) {
  const response = await fetch("ristar-translator.wasm");
  if (!response.ok) throw new Error("cannot load the translator: HTTP " + response.status);
  const { instance } = await WebAssembly.instantiateStreaming(response, {});
  const translator = instance.exports;
  const address = translator.rom_buffer(rom.length);
  new Uint8Array(translator.memory.buffer, address, rom.length).set(rom);
  const status = translator.translate_rom();
  // Copied out, so that the translator's whole memory is freed before the game runs.
  const output = new Uint8Array(translator.memory.buffer, translator.output_pointer(),
    translator.output_length()).slice();
  if (status !== TRANSLATED) throw new Error(new TextDecoder().decode(output));
  return output.buffer;
}

function boot(game) {
  const gameUrl = URL.createObjectURL(new Blob([game], { type: "application/wasm" }));
  return createRistar({
    noInitialRun: true,
    dynamicLibraries: [GAME_MODULE],
    locateFile: (path) => (path === GAME_MODULE ? gameUrl : path),
    print: (text) => {
      console.log(text);
      postMessage({ type: "log", text: String(text) });
    },
    printErr: (text) => {
      console.error(text);
      postMessage({ type: "log", text: String(text) });
    },
  }).then((module) => {
    Module = module;
    install();
  }).finally(() => URL.revokeObjectURL(gameUrl));
}

function install() {
  Module.webPresent = (pointer, width, height, frame) => {
    const source = new Uint32Array(Module.HEAPU8.buffer, pointer, W.SCREEN_W * W.SCREEN_H);
    pixels.set(source);
    if (width < W.SCREEN_W) {
      for (let y = 0; y < W.SCREEN_H; y++)
        pixels.fill(0, y * W.SCREEN_W + width, (y + 1) * W.SCREEN_W);
    }
    Atomics.store(control, W.WIDTH, width);
    Atomics.store(control, W.FRAME, frame + 1);
    Atomics.notify(control, W.FRAME);
  };

  Module.webPollPad = (player, frame) => {
    if (player !== 0) return 0;
    const pad = (movieEvents ? movieButtons(frame) : Atomics.load(control, W.PAD)) >>> 0;
    Atomics.store(control, W.LAST_PAD, pad | 0);
    return pad;
  };

  Module.webAudio = (pointer, frames) => {
    if (!Atomics.load(control, W.AUDIO_ON)) return;
    const write = Atomics.load(control, W.AUDIO_WRITE);
    const queued = (write - Atomics.load(control, W.AUDIO_READ)) | 0;
    if (queued + frames > W.AUDIO_RING_FRAMES) return;
    const samples = new Int16Array(Module.HEAPU8.buffer, pointer, frames * 2);
    const at = (write & (W.AUDIO_RING_FRAMES - 1)) * 2;
    const first = Math.min(samples.length, audio.length - at);
    audio.set(samples.subarray(0, first), at);
    audio.set(samples.subarray(first), 0);
    Atomics.store(control, W.AUDIO_WRITE, (write + frames) | 0);
  };

  Module.webQuitRequested = () => (Atomics.load(control, W.STOP) ? 1 : 0);

  Module.webPace = () => {
    if (!pacing) return;
    if (Atomics.load(control, W.PAUSE)) {
      while (Atomics.load(control, W.PAUSE))
        Atomics.wait(control, W.PAUSE, 1, 100);
      nextDeadline = performance.now();
    }
    const now = performance.now();
    if (now > nextDeadline + 100) nextDeadline = now;
    nextDeadline += frameInterval();
    for (;;) {
      const remain = nextDeadline - performance.now();
      if (remain <= 0) break;
      Atomics.wait(control, W.WAKE, 0, Math.max(1, Math.ceil(remain)));
    }
  };
}

// The sound device's clock is the real one, as in backend_sdl.c: a frame lasts as long
// as its sound plays, so the frame time follows how much sound is queued.
function frameInterval() {
  if (!Atomics.load(control, W.AUDIO_ON)) {
    audioLevel = W.AUDIO_TARGET_FRAMES;
    return FRAME_MS;
  }
  const queued = (Atomics.load(control, W.AUDIO_WRITE) - Atomics.load(control, W.AUDIO_READ)) | 0;
  audioLevel += (queued - audioLevel) / 16;
  const correction = (audioLevel - W.AUDIO_TARGET_FRAMES) / (W.AUDIO_RATE / 2);
  return FRAME_MS * (1 + Math.max(-0.02, Math.min(0.02, correction)));
}

function parseMovie(text) {
  const events = [];
  for (const line of text.split("\n")) {
    const match = line.trim().match(/^(\d+)\s+(\S+)/);
    if (!match) continue;
    let buttons = 0;
    for (const key of match[2]) buttons |= MOVIE_BUTTONS[key] || 0;
    events.push([Number(match[1]), buttons]);
  }
  events.sort((a, b) => a[0] - b[0]);
  return events;
}

function movieButtons(frame) {
  let buttons = 0;
  for (let i = 0; i < movieEvents.length && movieEvents[i][0] <= frame; i++)
    buttons = movieEvents[i][1];
  return buttons;
}

function start(message) {
  pacing = message.pacing !== false;
  frameLimit = message.frames | 0;
  wantHash = !!message.hash;
  movieEvents = message.movieText ? parseMovie(message.movieText) : null;
  nextDeadline = 0;
  Atomics.store(control, W.STOP, 0);
  Atomics.store(control, W.PAUSE, 0);

  try {
    Module.FS.mkdir("/rom");
  } catch (error) {
  }
  Module.FS.writeFile("/rom/ristar.md", new Uint8Array(message.rom));
  if (wantHash) {
    try {
      Module.FS.mkdir("/out");
    } catch (error) {
    }
  }

  const args = ["--rom", "/rom/ristar.md"];
  if (frameLimit) args.push("--frames", String(frameLimit));
  if (wantHash) args.push("--out", "/out");

  postMessage({ type: "started" });
  let error = "";
  try {
    Module.callMain(args);
  } catch (failure) {
    error = String(failure);
  }

  if (Atomics.load(control, W.STOP)) {
    postMessage({ type: "stopped" });
    return;
  }
  if (error) {
    postMessage({ type: "error", message: error });
    return;
  }
  if (!wantHash) {
    postMessage({ type: "stopped" });
    return;
  }
  try {
    const text = Module.FS.readFile("/out/hashes.txt", { encoding: "utf8" });
    const lines = text.trim().split("\n");
    const line = lines[lines.length - 1].trim();
    console.log(line);
    postMessage({ type: "done", line });
  } catch (failure) {
    postMessage({ type: "error", message: "cannot read hashes: " + failure });
  }
}
