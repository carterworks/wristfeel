#!/usr/bin/env node

import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

// "game" compares frames with the native game in RUN and measures the speed; "player" does what a player does.
const [part, base, romFile, run] = process.argv.slice(2);

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function frameLine(file, frame) {
  for (const line of fs.readFileSync(file, "utf8").trim().split("\n")) {
    const text = line.trim();
    if (text && !text.startsWith("#") && text.split(" ")[0] === String(frame)) return text;
  }
  throw new Error("no frame " + frame + " line in " + file);
}

class CDP {
  constructor(ws) {
    this.ws = ws;
    this.nextId = 1;
    this.pending = new Map();
    this.handlers = new Map();
    ws.addEventListener("message", (event) => {
      const message = JSON.parse(event.data);
      if (message.id) {
        const pending = this.pending.get(message.id);
        if (!pending) return;
        this.pending.delete(message.id);
        if (message.error) pending.reject(new Error(message.error.message));
        else pending.resolve(message.result);
        return;
      }
      const handler = this.handlers.get(message.method);
      if (handler) handler(message.params);
    });
  }

  on(method, handler) {
    this.handlers.set(method, handler);
  }

  send(method, params = {}) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      setTimeout(() => reject(new Error("no answer from Chromium to " + JSON.stringify({ method, params }))), 30000).unref();
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }
}

async function waitFor(what, fn, timeoutMs) {
  const start = Date.now();
  let lastError = null;
  while (Date.now() - start < timeoutMs) {
    try {
      const value = await fn();
      if (value) return value;
      lastError = null;
    } catch (error) {
      lastError = error;
    }
    await sleep(100);
  }
  throw new Error("timeout waiting for " + what + (lastError ? ": " + lastError : ""));
}

async function waitForDevTools(profile, spawnError) {
  const file = path.join(profile, "DevToolsActivePort");
  const start = Date.now();
  while (Date.now() - start < 30000) {
    if (spawnError.value) throw new Error("cannot start chromium: " + spawnError.value.message);
    if (fs.existsSync(file)) {
      const text = fs.readFileSync(file, "utf8").trim().split("\n");
      if (text.length >= 2) return { port: Number(text[0]), path: text[1] };
    }
    await sleep(100);
  }
  throw new Error("chromium did not write DevToolsActivePort");
}

// What a player does, on a browser that has seen nothing: a wrong file, the right one,
// sound at the first key, a second visit that starts from the saved copy, and deleting it.
async function playerJourney({ cdp, evaluate, base, profile }) {
  const stats = () => evaluate("window.__stats()");
  const statusText = () => evaluate("document.getElementById('rom-status').textContent");
  const progress = () => evaluate("window.__testState.progress.join(' | ')");
  const button = (name) => "document.querySelector('button[aria-label=\"" + name + "\"]')";
  const isOffered = (name) => evaluate("!!" + button(name));
  const click = (name) => evaluate(button(name) + ".click()");
  const loadPage = async () => {
    await evaluate("window.__stale = true; location.href = " + JSON.stringify(base + "/"));
    await waitFor("the page", () => evaluate("!window.__stale && !!window.__stats"), 20000);
  };
  const choose = async (file) => {
    const { root } = await cdp.send("DOM.getDocument");
    const { nodeId } = await cdp.send("DOM.querySelector", { nodeId: root.nodeId, selector: "#file" });
    await cdp.send("DOM.setFileInputFiles", { nodeId, files: [file] });
  };
  const playing = (what) => waitFor(what, async () => {
    const error = await evaluate("window.__testState.error");
    if (error) throw new Error(error);
    const now = await stats();
    return now.running && now.frame > 30;
  }, 120000);
  const expect = (what, ok) => {
    if (!ok) throw new Error("player journey: " + what);
  };

  await loadPage();
  await evaluate("caches.delete('ristar-game')");
  await loadPage();
  await waitFor("the button for the ROM", () => isOffered("Choose the ROM file"), 5000);
  expect("Play is offered with nothing saved", !(await isOffered("Play")));

  const wrong = path.join(profile, "wrong.md");
  fs.writeFileSync(wrong, "not a ROM");
  await choose(wrong);
  await waitFor("the wrong file to be refused", async () =>
    (await statusText()).startsWith("This is not the ROM"), 10000);

  await loadPage();
  const firstStart = Date.now();
  await choose(romFile);
  await playing("the first visit's game");
  const firstSeconds = (Date.now() - firstStart) / 1000;
  expect("the first visit did not translate", (await progress()).includes("Translating"));

  await cdp.send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "ArrowUp", code: "ArrowUp",
    windowsVirtualKeyCode: 38, nativeVirtualKeyCode: 38 });
  await waitFor("sound", async () => (await stats()).sound, 10000);
  await waitFor("the title music", async () => (await stats()).loudest > 1000, 60000);
  const before = await stats();
  const started = Date.now();
  await sleep(10000);
  const after = await stats();
  const seconds = (Date.now() - started) / 1000;
  const soundRate = (after.soundPlayed - before.soundPlayed) / seconds;
  const soundFps = (after.frame - before.frame) / seconds;
  console.log("sound played=" + soundRate.toFixed(0) + "/s fps=" + soundFps.toFixed(2)
    + " queued=" + after.soundQueued + " loudest=" + after.loudest);
  expect("the sound runs at " + soundRate.toFixed(0) + " samples a second",
    soundRate > 46500 && soundRate < 49500);
  expect("with sound the game runs at " + soundFps.toFixed(2) + " fps", soundFps > 58.5 && soundFps < 61.5);

  await loadPage();
  await waitFor("Play to be offered", () => isOffered("Play"), 5000);
  const secondStart = Date.now();
  await click("Play");
  await playing("the second visit's game");
  const secondSeconds = (Date.now() - secondStart) / 1000;
  expect("the second visit translated again", !(await progress()).includes("Translating"));

  await loadPage();
  await waitFor("Play to be offered", () => isOffered("Play"), 5000);
  const page = await cdp.send("Page.captureScreenshot", { format: "png" });
  fs.writeFileSync(path.join(run, "page.png"), Buffer.from(page.data, "base64"));
  await click("Delete the saved ROM");
  await waitFor("Play to go away", async () => !(await isOffered("Play")), 5000);
  expect("something is still saved", !(await evaluate("caches.has('ristar-game')")));
  console.log("journey first_visit=" + firstSeconds.toFixed(1) + " second_visit="
    + secondSeconds.toFixed(1));
}

async function main() {
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), "ristar-web-check-"));
  const chrome = spawn(process.env.CHROMIUM || "chromium", [
    "--headless", "--no-sandbox", "--disable-gpu", "--disable-dev-shm-usage",
    "--hide-scrollbars", "--no-first-run", "--no-default-browser-check",
    "--disable-background-timer-throttling", "--disable-renderer-backgrounding",
    "--disable-backgrounding-occluded-windows",
    "--window-size=1280,900", "--remote-debugging-port=0",
    "--user-data-dir=" + profile, "about:blank",
  ], { stdio: ["ignore", "ignore", "pipe"] });

  let chromeError = "";
  const spawnError = { value: null };
  chrome.on("error", (error) => {
    spawnError.value = error;
  });
  chrome.stderr.on("data", (chunk) => {
    chromeError += chunk;
  });

  let ws = null;
  try {
    const devtools = await waitForDevTools(profile, spawnError);
    const created = await fetch("http://127.0.0.1:" + devtools.port + "/json/new?about:blank",
      { method: "PUT" });
    const target = await created.json();
    ws = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((resolve, reject) => {
      ws.addEventListener("open", resolve, { once: true });
      ws.addEventListener("error", reject, { once: true });
    });

    const cdp = new CDP(ws);
    const consoleLines = [];
    cdp.on("Runtime.consoleAPICalled", (params) => {
      consoleLines.push(params.args.map((arg) => arg.value ?? arg.description ?? "").join(" "));
    });
    cdp.on("Runtime.exceptionThrown", (params) => {
      consoleLines.push("EXCEPTION " + JSON.stringify(params.exceptionDetails.text));
    });
    await cdp.send("Page.enable");
    await cdp.send("Runtime.enable");
    await cdp.send("Emulation.setDeviceMetricsOverride",
      { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });

    const evaluate = async (expression) => {
      const reply = await cdp.send("Runtime.evaluate",
        { expression, returnByValue: true, awaitPromise: true });
      if (reply.exceptionDetails)
        throw new Error(reply.exceptionDetails.exception?.description || "evaluate failed");
      return reply.result.value;
    };

    const state = async () => {
      const text = await evaluate("window.__testState ? JSON.stringify(window.__testState) : ''");
      return text ? JSON.parse(text) : null;
    };

    async function runTest(query) {
      consoleLines.length = 0;
      const started = Date.now();
      await evaluate("window.__testState = null; location.href = " + JSON.stringify(base + "/" + query));
      const result = await waitFor("test " + query, async () => {
        const current = await state();
        return current && current.done ? current : null;
      }, 240000);
      result.seconds = (Date.now() - started) / 1000;
      return result;
    }

    async function screenshot(file) {
      const rect = await evaluate(
        "(() => { const r = document.getElementById('screen').getBoundingClientRect();" +
        " return { x: r.x, y: r.y, width: r.width, height: r.height }; })()");
      const shot = await cdp.send("Page.captureScreenshot", {
        format: "png",
        clip: { x: rect.x, y: rect.y, width: rect.width, height: rect.height, scale: 1 },
      });
      fs.writeFileSync(file, Buffer.from(shot.data, "base64"));
      return rect;
    }

    if (part === "player") {
      await playerJourney({ cdp, evaluate, base, profile });
      return;
    }

    for (const [movie, frames] of [["idle", 600], ["idle", 900], ["level1", 1200], ["level1", 2000]]) {
      const result = await runTest("?rom=/__test/rom&movie=/__test/movie/" + movie + "&frames=" + frames + "&hash=1");
      const native = frameLine(path.join(run, movie, "hashes.txt"), frames - 1);
      if (result.line !== native)
        throw new Error(movie + " frame " + frames + ": browser " + result.line + ", native " + native
          + "\n" + consoleLines.slice(-20).join("\n"));
      await screenshot(path.join(run, movie + "-" + frames + ".png"));
      console.log(movie + " " + frames + " frames equal to native, " + result.seconds.toFixed(1) + " s");
    }

    await evaluate("location.href = " + JSON.stringify(base + "/?rom=/__test/rom"));
    await waitFor("paced game", async () => {
      const text = await evaluate("window.__stats ? JSON.stringify(window.__stats()) : ''");
      if (!text) return null;
      const stats = JSON.parse(text);
      return stats.running && stats.frame > 30 ? stats : null;
    }, 120000);

    await cdp.send("Page.bringToFront");
    await cdp.send("Input.dispatchKeyEvent", {
      type: "rawKeyDown", key: "ArrowRight", code: "ArrowRight",
      windowsVirtualKeyCode: 39, nativeVirtualKeyCode: 39,
    });
    const heldRight = async () => ((await evaluate("window.__lastPad ? window.__lastPad() : 0")) & 8) !== 0;
    await waitFor("ArrowRight to reach the game", heldRight, 5000);
    await cdp.send("Input.dispatchKeyEvent", {
      type: "keyUp", key: "ArrowRight", code: "ArrowRight",
      windowsVirtualKeyCode: 39, nativeVirtualKeyCode: 39,
    });
    await waitFor("ArrowRight's release", async () => !(await heldRight()), 5000);

    const start = await evaluate("window.__stats()");
    const wallStart = Date.now();
    await sleep(10000);
    const end = await evaluate("window.__stats()");
    const wallEnd = Date.now();
    const fps = (end.frame - start.frame) * 1000 / (wallEnd - wallStart);
    console.log("fps=" + fps.toFixed(1));
    if (fps < 59 || fps > 61) throw new Error("the game runs at " + fps.toFixed(2) + " fps");
  } finally {
    if (ws) ws.close();
    chrome.kill("SIGKILL");
    await sleep(200);
    fs.rmSync(profile, { recursive: true, force: true });
    if (chromeError && process.env.WEB_CHECK_VERBOSE)
      console.error(chromeError.split("\n").slice(-20).join("\n"));
  }
}

main().catch((error) => {
  console.error("browser_check: " + error.message);
  process.exit(1);
});
