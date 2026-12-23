// Shows the launcher, a Blood program (src/launcher_web), on a canvas. Over it lie the things that only a
// browser can give: real buttons, the text for screen readers, the links and the screen of the game.
import { EV, FACE } from "./ui/abi.js";
import { clampTimeoutMs, semantics } from "./ui/host.js";
import { drawQuads2d } from "./ui/render.js";
import { openWindow } from "./ui/window.js";

// The order is that of Word in src/launcher_web/surface.blood and of Request in src/launcher/launcher.blood.
const WORDS = ["height", "file", "progress", "seconds", "frame rate", "playing", "problem", "idle", "ask",
  "key down", "key up", "keys lost", "gamepads", "gamepad", "holds"];
const REQUESTS = ["choose", "check", "cancel", "play", "forget", "stop", "fullscreen"];
const SLOTS = { 1: "screen", 4: "links" };
const NOTE = 2;
const KEYS = 3;
const TITLE_SIZE = 24;

const el = (id) => document.getElementById(id);
const inside = (r, [x, y, w, h]) =>
  r.x + 1 >= x && r.y + 1 >= y && r.x < x + w && r.y + r.h <= y + h + 1;

// Makes the children of `parent` what `items` say. An element whose text stays is left alone: it may be
// selected, or be where a screen reader stands.
function fill(parent, items) {
  items.forEach((item, i) => {
    let part = parent.children[i];
    if (part?.localName !== item.tag) {
      const made = document.createElement(item.tag);
      if (part) part.replaceWith(made);
      else parent.append(made);
      part = made;
    }
    if (item.role) part.setAttribute("role", item.role);
    if (item.hidden) part.setAttribute("aria-hidden", "true");
    else part.removeAttribute("aria-hidden");
    if (item.parts) fill(part, item.parts);
    else {
      const { x, y, w, h, size, weight, face, align, ink } = item.run;
      if (part.textContent !== item.text) part.textContent = item.text;
      part.className = face === FACE.mono || face === FACE.tabularMono ? "mono" : "";
      Object.assign(part.style, { left: x + "px", top: y + "px", width: w + "px", minHeight: h + "px",
        lineHeight: item.hidden ? h + "px" : "", fontSize: size + "px", fontWeight: weight, textAlign: align ? "center" : "", color: ink });
    }
  });
  while (parent.children.length > items.length) parent.lastElementChild.remove();
}

// Resolves to `tell(word, number, text)`, whose answer is the launcher's, and to `ask`, which does the same without
// a look at what changed. `perform` gets each request.
export async function openLauncher(perform) {
  const root = el("launcher");
  const canvas = el("paint");
  const ink = canvas.getContext("2d");
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  const bytes = await (await fetch("launcher.wasm")).arrayBuffer();
  let width = root.clientWidth;
  let height = innerHeight;
  let scale = 0;
  let timer = 0;
  let painted = "";
  let byPointer = false;
  const ui = await openWindow(bytes, width, height, reduced.matches);
  const ask = (word, number = 0, text = "") =>
    ui.edit(performance.now(), 0n, WORDS.indexOf(word), Math.min(number, 0xffffffff), 0, text);
  const sync = semantics(el("access"), null, step, () => false, () => byPointer);

  function step(kind = 0, mods = 0, a = 0, b = 0) {
    const frame = ui.step(performance.now(), kind, mods, a, b);
    frame.pointerFocus = byPointer;
    place(frame);
    write(frame);
    paint(frame);
    sync(frame, kind === EV.down);
    schedule(frame.wakeup);
    fit();
    const wanted = REQUESTS.filter((_, i) => ask("ask", i));
    for (const request of wanted) perform(request);
    return frame;
  }

  // Most frames change a number in the text only, and while the game plays each repaint would cost it time.
  function paint(frame) {
    const shapes = [scale, width, height, frame.focus, byPointer, ...frame.quads].join();
    if (shapes === painted) return;
    painted = shapes;
    drawQuads2d(ink, frame, width, height, scale);
  }

  function schedule(wakeup) {
    cancelAnimationFrame(timer);
    clearTimeout(timer);
    timer = wakeup.kind === "now" ? requestAnimationFrame(() => step())
      : wakeup.kind === "at" ? setTimeout(step, clampTimeoutMs(wakeup.deadline - performance.now())) : 0;
  }

  function fit() {
    const ratio = devicePixelRatio || 1;
    if (root.clientWidth === width && scale === ratio && canvas.height === Math.round(height * ratio)) return;
    width = root.clientWidth;
    scale = ratio;
    canvas.width = Math.round(width * scale);
    canvas.height = Math.round(height * scale);
    painted = "";
    root.style.height = height + "px";
    step(EV.resize, 0, Math.round(width * 16), Math.round(height * 16));
  }

  // The page is as high as its text, and scrolls like any other.
  function place(frame) {
    for (const [slot, id] of Object.entries(SLOTS)) {
      const found = frame.surfaces.find((s) => s.slotId === Number(slot));
      el(id).hidden = !found;
      if (!found) continue;
      const [x, y, w, h] = found.rect;
      Object.assign(el(id).style, { left: x + "px", top: y + "px", width: w + "px", height: h + "px" });
      if (id === "links") height = Math.max(innerHeight, Math.ceil(y + h) + 24);
    }
  }

  // The text of the frame, as elements in the places that Blood gave it.
  function write(frame) {
    const area = (slot) => frame.surfaces.find((s) => s.slotId === slot)?.rect ?? [0, 0, 0, 0];
    const rows = new Map();
    const note = [];
    const free = [];
    for (const run of frame.runs) {
      const item = { tag: "span", text: run.text, run };
      if (frame.controls.some((control) => inside(run, control.rect))) free.push({ ...item, hidden: true });
      else if (inside(run, area(NOTE))) note.push(item);
      else if (inside(run, area(KEYS))) rows.set(run.y, [...(rows.get(run.y) ?? []), { ...item, role: "cell" }]);
      else free.push({ ...item, tag: run.size >= TITLE_SIZE ? "h1" : "p" });
    }
    const table = [...rows.values()].map((cells) => ({ tag: "div", role: "row", parts: cells }));
    fill(el("rom-status"), note);
    fill(el("words"), table.length ? [...free, { tag: "div", role: "table", parts: table }] : free);
  }

  const point = (kind, event) => {
    const box = root.getBoundingClientRect();
    const at = { x: event.clientX - box.left, y: event.clientY - box.top, h: 0 };
    const frame = step(kind, 0, Math.round(at.x * 16), Math.round(at.y * 16));
    const pressable = frame.controls.some((control) => inside(at, control.rect));
    root.style.cursor = pressable ? "pointer" : "";
    if (kind === EV.down && pressable) root.setPointerCapture(event.pointerId);
  };
  root.addEventListener("pointerdown", (event) => {
    if (event.button !== 0 || !event.isPrimary || event.target.closest("a")) return;
    byPointer = true;
    el("access").classList.add("pointer-focus");
    point(EV.down, event);
  });
  root.addEventListener("pointermove", (event) => event.isPrimary && point(EV.move, event));
  root.addEventListener("pointerup", (event) => event.isPrimary && point(EV.up, event));
  root.addEventListener("pointercancel", () => step(EV.blur));
  root.addEventListener("pointerleave", () => step(EV.move, 0, -16, -16));
  addEventListener("keydown", (event) => {
    if (event.key !== "Tab") return;
    byPointer = false;
    el("access").classList.remove("pointer-focus");
    step(EV.key);
  });
  addEventListener("resize", () => tell("height", innerHeight));

  function tell(word, number, text) {
    const answer = ask(word, number, text);
    step();
    return answer;
  }
  tell("height", innerHeight);
  return { tell, ask };
}
