importScripts("shared.js");
importScripts("version.js");

const W = self.RISTAR_WEB;
const FRAME_MS = 1000 * 1000 / 59920;
const MOVIE_BUTTONS = {
  U: W.PAD_UP, D: W.PAD_DOWN, L: W.PAD_LEFT, R: W.PAD_RIGHT,
  A: W.PAD_A, B: W.PAD_B, C: W.PAD_C, S: W.PAD_START,
};

let control = null;
let pixels = null;
let audio = null;
let audioLevel = W.AUDIO_TARGET_FRAMES;
let platform = null;
let machine = 0;
let pacing = true;
let frameLimit = 0;
let wantHash = false;
let lastPrinted = "";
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

async function siteFile(name) {
  const response = await fetch(name);
  if (!response.ok) throw new Error("cannot load " + name + ": HTTP " + response.status);
  return response;
}

// A copy in the memory of a Blood module, as the pointer and the length by which it takes bytes.
function given(module, bytes) {
  const pointer = module.blood_alloc(bytes.length, 16) >>> 0;
  if (!pointer) throw new Error("not enough memory");
  new Uint8Array(module.memory.buffer, pointer, bytes.length).set(bytes);
  return [pointer, bytes.length];
}

async function translate(rom) {
  let translator = null;
  let game = null;
  const env = {
    page_finish_translation(isTranslated, pointer, length) {
      // Copied out, so that the translator's whole memory is freed before the game runs.
      const result = new Uint8Array(translator.memory.buffer, pointer, length).slice();
      if (!isTranslated) throw new Error(new TextDecoder().decode(result));
      game = result.buffer;
    },
  };
  const [{ instance }, database] = await Promise.all([
    WebAssembly.instantiateStreaming(siteFile("ristar-translator.wasm"), { env }),
    siteFile("ristar-database.txt").then((response) => response.arrayBuffer()),
  ]);
  translator = instance.exports;
  translator.translate_rom(...given(translator, rom), ...given(translator, new Uint8Array(database)));
  return game;
}

class GameOver extends Error {}

// The platform owns the memory, in which the game keeps the console. Each calls the other's functions
// by name. The platform is there first, so what it calls are functions that find the game later.
async function boot(bytes) {
  const module = await WebAssembly.compile(bytes);
  let game = null;
  const env = { ...page };
  for (const { name, kind } of WebAssembly.Module.exports(module))
    if (kind === "function") env[name] = (first, second) => game[name](first, second);
  const { instance } = await WebAssembly.instantiateStreaming(siteFile("ristar-platform.wasm"), { env });
  platform = instance.exports;
  const [layout] = WebAssembly.Module.customSections(module, "layout");
  const [size, align, slots] = new Uint32Array(layout);
  const memoryBase = platform.blood_alloc(size, align) >>> 0;
  if (!memoryBase) throw new Error("not enough memory for the game");
  // The module holds only the start of the game's memory, and the game takes the rest to be zero.
  new Uint8Array(platform.memory.buffer, memoryBase, size).fill(0);
  const translated = await WebAssembly.instantiate(module, {
    env: {
      ...platform,
      __memory_base: memoryBase,
      __table_base: 0,
      __indirect_function_table: new WebAssembly.Table({ element: "anyfunc", initial: slots }),
    },
  });
  game = translated.exports;
  machine = memoryBase + game.m68k_machine.value;
}

function textAt(pointer, length) {
  return new TextDecoder().decode(new Uint8Array(platform.memory.buffer, pointer, length));
}

const page = {
  page_present(pointer, width, frame) {
    const source = new Uint32Array(platform.memory.buffer, pointer, W.SCREEN_W * W.SCREEN_H);
    pixels.set(source);
    if (width < W.SCREEN_W) {
      for (let y = 0; y < W.SCREEN_H; y++)
        pixels.fill(0, y * W.SCREEN_W + width, (y + 1) * W.SCREEN_W);
    }
    Atomics.store(control, W.WIDTH, width);
    Atomics.store(control, W.FRAME, frame + 1);
    Atomics.notify(control, W.FRAME);
  },

  page_buttons(player, frame) {
    if (player !== 0) return 0;
    const pad = (movieEvents ? movieButtons(frame) : Atomics.load(control, W.PAD)) >>> 0;
    Atomics.store(control, W.LAST_PAD, pad | 0);
    return pad;
  },

  page_play(pointer, frames) {
    if (!Atomics.load(control, W.AUDIO_ON)) return;
    const write = Atomics.load(control, W.AUDIO_WRITE);
    const queued = (write - Atomics.load(control, W.AUDIO_READ)) | 0;
    if (queued + frames > W.AUDIO_RING_FRAMES) return;
    const samples = new Int16Array(platform.memory.buffer, pointer, frames * 2);
    const at = (write & (W.AUDIO_RING_FRAMES - 1)) * 2;
    const first = Math.min(samples.length, audio.length - at);
    audio.set(samples.subarray(0, first), at);
    audio.set(samples.subarray(first), 0);
    Atomics.store(control, W.AUDIO_WRITE, (write + frames) | 0);
  },

  page_wants_to_quit: () => (Atomics.load(control, W.STOP) ? 1 : 0),

  page_wait_for_next_frame() {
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
  },

  page_print(pointer, length) {
    lastPrinted = textAt(pointer, length);
    console.log(lastPrinted);
  },

  page_print_error(pointer, length) {
    const text = textAt(pointer, length);
    console.error(text);
    postMessage({ type: "log", text });
  },

  page_exit(status) {
    throw new GameOver("exit status " + status);
  },
};

// The sound device's clock is the real one, as in src/window/pacing.blood: a frame lasts as long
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

  postMessage({ type: "started" });
  let error = "";
  try {
    const rom = given(platform, new Uint8Array(message.rom));
    platform.start_game(machine, ...rom, frameLimit, wantHash);
  } catch (failure) {
    if (!(failure instanceof GameOver)) error = String(failure);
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
  postMessage({ type: "done", line: lastPrinted });
}
