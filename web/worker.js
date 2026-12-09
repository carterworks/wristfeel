importScripts("shared.js");
importScripts("ristar-web.js");

const W = self.RISTAR_WEB;
const FRAME_MS = 1000 * 1000 / 59920;
const MOVIE_BUTTONS = {
  U: W.PAD_UP, D: W.PAD_DOWN, L: W.PAD_LEFT, R: W.PAD_RIGHT,
  A: W.PAD_A, B: W.PAD_B, C: W.PAD_C, S: W.PAD_START,
};

let control = null;
let pixels = null;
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
    boot();
  } else if (message.type === "start") {
    start(message);
  }
};

function boot() {
  createRistar({
    noInitialRun: true,
    locateFile: (path) => path,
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
    postMessage({ type: "loaded" });
  }).catch((error) => {
    postMessage({ type: "error", message: "module load: " + error });
  });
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
    nextDeadline += FRAME_MS;
    for (;;) {
      const remain = nextDeadline - performance.now();
      if (remain <= 0) break;
      Atomics.wait(control, W.WAKE, 0, Math.max(1, Math.ceil(remain)));
    }
  };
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
