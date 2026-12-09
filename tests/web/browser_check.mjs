#!/usr/bin/env node

import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const args = new Map();
for (let i = 2; i < process.argv.length; i += 2)
  args.set(process.argv[i].replace(/^--/, ""), process.argv[i + 1]);

const port = args.get("port");
const shots = args.get("shots") || "build/web/shots";
const nativeIdle = args.get("native-idle");
const nativeLevel = args.get("native-level");
const keysOnly = args.has("keys-only");
const singleQuery = args.get("query");

if (!port || !nativeIdle || !nativeLevel) {
  console.error("usage: browser_check.mjs --port N --native-idle FILE --native-level FILE " +
    "[--shots DIR]");
  process.exit(2);
}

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

async function main() {
  fs.mkdirSync(shots, { recursive: true });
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

    const base = "http://127.0.0.1:" + port;
    const state = async () => {
      const text = await evaluate("window.__testState ? JSON.stringify(window.__testState) : ''");
      return text ? JSON.parse(text) : null;
    };

    async function runTest(query) {
      consoleLines.length = 0;
      const started = Date.now();
      await evaluate("location.href = " + JSON.stringify(base + "/" + query));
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

    if (singleQuery) {
      const result = await runTest(singleQuery);
      console.log(JSON.stringify(result));
      console.log(JSON.stringify(consoleLines));
      return;
    }

    const idle = keysOnly ? null : await runTest("?rom=/__test/rom&movie=/__test/movie/idle&frames=600&hash=1");
    const idleLine = idle ? idle.line : "";
    const idleNative = keysOnly ? "" : frameLine(nativeIdle, 599);
    const idleEqual = keysOnly || idleLine === idleNative;
    if (!keysOnly) {
      console.log("idle browser: " + idleLine + " seconds=" + idle.seconds.toFixed(2));
      console.log("idle native:  " + idleNative);
      if (!consoleLines.includes(idleLine))
        throw new Error("the page console did not receive the final hash line");
      if (!idleEqual) throw new Error("idle 600 frame hashes differ");
    }

    const level = keysOnly ? null : await runTest("?rom=/__test/rom&movie=/__test/movie/level1&frames=1400&hash=1");
    const levelLine = level ? level.line : "";
    const levelNative = keysOnly ? "" : frameLine(nativeLevel, 1399);
    const levelEqual = keysOnly || levelLine === levelNative;
    if (!keysOnly) {
      console.log("level1 browser: " + levelLine + " seconds=" + level.seconds.toFixed(2));
      console.log("level1 native:  " + levelNative);
      if (!levelEqual) throw new Error("level1 1400 frame hashes differ");

      const title = await runTest("?rom=/__test/rom&movie=/__test/movie/idle&frames=900&hash=1");
      const titleNative = frameLine(nativeIdle, 899);
      console.log("frame900 browser: " + title.line + " seconds=" + title.seconds.toFixed(2));
      console.log("frame900 native:  " + titleNative);
      if (title.line !== titleNative) throw new Error("frame 900 hash differs");
      await screenshot(path.join(shots, "title.png"));
      console.log("screenshot " + path.join(shots, "title.png"));

      const titleScreen = await runTest("?rom=/__test/rom&movie=/__test/movie/level1&frames=1200&hash=1");
      const titleScreenNative = frameLine(nativeLevel, 1199);
      console.log("frame1200 browser: " + titleScreen.line + " seconds=" + titleScreen.seconds.toFixed(2));
      console.log("frame1200 native:  " + titleScreenNative);
      if (titleScreen.line !== titleScreenNative) throw new Error("frame 1200 hash differs");
      await screenshot(path.join(shots, "title-screen.png"));
      console.log("screenshot " + path.join(shots, "title-screen.png"));

      const levelShot = await runTest("?rom=/__test/rom&movie=/__test/movie/level1&frames=2000&hash=1");
      const levelShotNative = frameLine(nativeLevel, 1999);
      console.log("frame2000 browser: " + levelShot.line + " seconds=" + levelShot.seconds.toFixed(2));
      console.log("frame2000 native:  " + levelShotNative);
      if (levelShot.line !== levelShotNative) throw new Error("frame 2000 hash differs");
      await screenshot(path.join(shots, "level1.png"));
      console.log("screenshot " + path.join(shots, "level1.png"));
    }

    await evaluate("location.href = " + JSON.stringify(base + "/?rom=/__test/rom"));
    await waitFor("paced game", async () => {
      const text = await evaluate("window.__stats ? JSON.stringify(window.__stats()) : ''");
      if (!text) return null;
      const stats = JSON.parse(text);
      return stats.running && stats.frame > 30 ? stats : null;
    }, 120000);

    await cdp.send("Page.bringToFront");
    await evaluate("window.__keyDebug = { down: 0, up: 0, last: '' };" +
      "window.addEventListener('keydown', (e) => { window.__keyDebug.down++;" +
      " window.__keyDebug.last = e.code + '/' + e.key; });" +
      "window.addEventListener('keyup', (e) => { window.__keyDebug.up++; });");
    await cdp.send("Input.dispatchKeyEvent", {
      type: "rawKeyDown", key: "ArrowRight", code: "ArrowRight",
      windowsVirtualKeyCode: 39, nativeVirtualKeyCode: 39,
    });
    let pressed = false;
    try {
      pressed = await waitFor("pad right to reach the game", async () => {
        const pad = await evaluate("window.__lastPad ? window.__lastPad() : -1");
        return (pad & 8) !== 0;
      }, 5000);
    } catch (error) {
      console.log("key debug: " + await evaluate(
        "JSON.stringify({ pad: window.__lastPad ? window.__lastPad() : null," +
        " rawPad: Atomics.load(window.__control, 2)," +
        " lastWord: Atomics.load(window.__control, 3)," +
        " stats: window.__stats ? window.__stats() : null, hidden: document.hidden," +
        " active: document.activeElement ? document.activeElement.tagName : null," +
        " keys: window.__keyDebug || null })"));
      console.log("console: " + JSON.stringify(consoleLines.slice(-8)));
      throw error;
    }
    if (!pressed) throw new Error("real DOM ArrowRight did not reach the game worker");
    await cdp.send("Input.dispatchKeyEvent", {
      type: "keyUp", key: "ArrowRight", code: "ArrowRight",
      windowsVirtualKeyCode: 39, nativeVirtualKeyCode: 39,
    });
    await waitFor("pad release", async () => {
      const pad = await evaluate("window.__lastPad ? window.__lastPad() : -1");
      return (pad & 8) === 0;
    }, 5000);
    const keyboardOk = true;

    const start = await evaluate("window.__stats()");
    const wallStart = Date.now();
    await sleep(10000);
    const end = await evaluate("window.__stats()");
    const wallEnd = Date.now();
    const fps = (end.frame - start.frame) * 1000 / (wallEnd - wallStart);
    console.log("paced frames=" + (end.frame - start.frame) +
      " seconds=" + ((wallEnd - wallStart) / 1000).toFixed(3) +
      " fps=" + fps.toFixed(2));

    const fpsOk = fps >= 59 && fps <= 61;
    console.log("idle600=" + (idleEqual ? "equal" : "differs"));
    console.log("level1_1400=" + (levelEqual ? "equal" : "differs"));
    console.log("keyboard=" + (keyboardOk ? "1" : "0"));
    console.log("fps=" + fps.toFixed(1));
    if (!fpsOk) throw new Error("pacing fps " + fps.toFixed(2) + " is outside 59-61");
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
