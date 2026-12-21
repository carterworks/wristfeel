// Differential execution of two Emscripten side modules built from the same generated C.
//
// Usage: node harness.mjs CONFIG.json
//
// CONFIG: { reference, candidate: paths of the two modules; rom: the ROM image the code
// reads; ramPatches: [{ address, file }] copied into RAM for odd-numbered states (so code
// that checks its RAM segment runs past the check); seed; seconds: time budget for the
// runs; maxStates: states per function at most; budget: runtime calls per run before
// m68k_sync starts returning 1; z80Entries: the Z80 addresses z80_driver_run dispatches
// on; z80PerRound: Z80 runs per round of 68000 functions }.
//
// Both modules are loaded the way the platform's dynamic linker loads a side module: the
// same memory layout, GOT.mem globals for ram/rom/rom_size, each its own function table
// at a non-zero __table_base and its own __stack_pointer, __wasm_apply_data_relocs and
// __wasm_call_ctors run. The 68000 functions are the m68k_functab entries, called through
// the table slots each module's relocations wrote. Each runs from seeded random CPU and
// RAM states in both modules, with the runtime functions implemented identically in JS
// (their answers drawn from a per-run random stream, so equivalent modules see equal
// answers) and every call recorded with a hash of the CPU state. The final CPU state,
// RAM, ROM, outcome, stack pointer and call log must agree. When the modules export
// z80_driver_image, its descriptor must agree too, and z80_driver_run (through the
// image's table slot) runs the same way from random Z80 states at the dispatch addresses.
//
// Prints one JSON object: counts, and the addresses of mismatching functions only (no
// generated code, ROM or memory content).

import fs from "node:fs";

const CPU = 0x1000;
const CPU_SIZE = 128;
const RAM = 0x10000;
const RAM_SIZE = 0x10000;
const ROM_SIZE_ADDRESS = 0x20000;
const Z80 = 0x30000;
const Z80_SIZE = 72;
const STACK_TOP = 0xf0000;
const ROM = 0x100000;
const ROM_MAX = 0x400000;
const MEMORY_BASE = 0x500000;
const TABLE_BASE = 3;
const PAGE = 65536;
const RAM_HASHED_CALLS = 4;
const FUNCTAB_ENTRY = 8;

// struct cpu on wasm32 (src/platform/m68k.h). A layout change only makes the random
// states less targeted: both modules still see the same bytes.
const D = 0, A = 32, PC = 64, USP = 68, FLAGS = 72, IMASK = 77, S = 78, IRQ = 79;
const CYCLES = 80, CYCLE_END = 88, PENDING = 96, REFRESH = 104, INSN_PC = 112;
const JUMP_FROM = 116, JUMP_KIND = 120;

// struct z80 and struct z80_image on wasm32 (src/platform/z80.h).
const Z80_IX = 16, Z80_SP = 20, Z80_PC = 22, Z80_WZ = 24, Z80_I = 26, Z80_IFF1 = 28;
const Z80_CYCLES = 40, Z80_BUDGET_END = 48, Z80_IMAGE = 56, Z80_RUN = 64;
const IMAGE_BASE = 0, IMAGE_SIZE = 2, IMAGE_CODE_END = 4, IMAGE_BYTES = 8, IMAGE_RANGES = 12;
const IMAGE_COUNT = 16, IMAGE_RUN = 20, IMAGE_LENGTH = 24;

class TrapSignal extends Error {}
class BudgetSignal extends Error {}

function mulberry32(seed) {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function hashBytes(bytes) {
  const words = new Int32Array(bytes.buffer, bytes.byteOffset, bytes.byteLength >> 2);
  let h = 0x811c9dc5 | 0;
  for (let i = 0; i < words.length; i++) h = Math.imul(h ^ words[i], 0x01000193);
  return h >>> 0;
}

function dylinkMemoryInfo(module) {
  const [section] = WebAssembly.Module.customSections(module, "dylink.0");
  if (!section) throw new Error("no dylink.0 section");
  const bytes = new Uint8Array(section);
  let pos = 0;
  const leb = () => {
    let result = 0, shift = 0, byte;
    do {
      byte = bytes[pos++];
      result += (byte & 0x7f) * 2 ** shift;
      shift += 7;
    } while (byte & 0x80);
    return result;
  };
  while (pos < bytes.length) {
    const id = bytes[pos++];
    const size = leb();
    const end = pos + size;
    if (id === 1) {
      const memorySize = leb();
      leb();
      return { memorySize, tableSize: leb() };
    }
    pos = end;
  }
  throw new Error("dylink.0 has no memory info");
}

// The runtime the modules import, shared by both: `run` holds the state of the current run.
class World {
  constructor(budget) {
    this.budget = budget;
  }

  begin(seed, state, stateSize) {
    this.random = mulberry32(seed);
    this.log = [];
    this.calls = 0;
    this.state = state;
    this.stateSize = stateSize;
    if (state === Z80) {
      this.z80Memory = new Uint8Array(0x10000);
      for (let i = 0; i < this.z80Memory.length; i++) this.z80Memory[i] = Math.floor(this.random() * 256);
    }
  }

  record(instance, name, args) {
    this.calls++;
    if (this.calls > 4 * this.budget) throw new BudgetSignal();
    const entry = [name, ...args, hashBytes(instance.u8.subarray(this.state, this.state + this.stateSize))];
    if (this.log.length < RAM_HASHED_CALLS) entry.push(hashBytes(instance.u8.subarray(RAM, RAM + RAM_SIZE)));
    this.log.push(entry.join(" "));
  }

  exhausted() {
    return this.calls > this.budget;
  }

  imports(instance, name) {
    const dv = () => instance.dv;
    const u8 = () => instance.u8;
    const world = this;
    const string = (at) => {
      let text = "";
      for (let i = at; u8()[i] !== 0 && text.length < 200; i++) text += String.fromCharCode(u8()[i]);
      return text;
    };
    // The variadic arguments a printf format names, read from the area the caller laid
    // out (4-byte slots, 8-byte aligned ones for %ll), and the area's alignment.
    const variadic = (format, args) => {
      const text = string(format);
      const values = [JSON.stringify(text), args % 16];
      let at = args;
      for (const conversion of text.matchAll(/%[0-9]*(ll)?[a-zA-Z]/g)) {
        if (conversion[1]) {
          at = (at + 7) & ~7;
          values.push(dv().getBigUint64(at, true).toString());
          at += 8;
        } else {
          values.push(dv().getUint32(at, true));
          at += 4;
        }
      }
      return values;
    };
    const setCycleEnd = (c) => {
      const cycles = dv().getBigInt64(c + CYCLES, true);
      dv().setBigInt64(c + CYCLE_END, cycles + BigInt(Math.floor(world.random() * 2000)), true);
    };
    const table = {
      m68k_sync(c, pc) {
        world.record(instance, "sync", [c, pc >>> 0]);
        dv().setUint32(c + PC, pc >>> 0, true);
        if (world.exhausted() || world.random() < 0.03) return 1;
        setCycleEnd(c);
        return 0;
      },
      m68k_irq_in_insn(c, ret) {
        world.record(instance, "irq_in_insn", [c, ret >>> 0]);
        return world.exhausted() || world.random() < 0.5 ? 1 : 0;
      },
      m68k_resume(c) {
        world.record(instance, "resume", [c]);
        if (world.exhausted() || world.random() < 0.4) return 0;
        const sp = dv().getUint32(c + A + 28, true);
        const at = (o) => u8()[RAM + ((sp + o) & 0xffff)];
        const target = ((at(0) << 24) | (at(1) << 16) | (at(2) << 8) | at(3)) >>> 0;
        dv().setUint32(c + PC, target, true);
        dv().setUint32(c + A + 28, (sp + 4) >>> 0, true);
        setCycleEnd(c);
        return 1;
      },
      m68k_jump(c) {
        world.record(instance, "jump", [c, dv().getUint32(c + PC, true), dv().getUint32(c + JUMP_FROM, true), u8()[c + JUMP_KIND]]);
      },
      m68k_set_sr(c, sr) {
        world.record(instance, "set_sr", [c, sr]);
        u8()[c + S] = (sr >> 13) & 1;
        u8()[c + IMASK] = (sr >> 8) & 7;
        for (let bit = 0; bit < 5; bit++) u8()[c + FLAGS + bit] = (sr >> (4 - bit)) & 1;
      },
      io_read8(address) {
        world.record(instance, "io_read8", [address >>> 0]);
        return Math.floor(world.random() * 0x100);
      },
      io_read16(address) {
        world.record(instance, "io_read16", [address >>> 0]);
        return Math.floor(world.random() * 0x10000);
      },
      io_write8(address, value) {
        world.record(instance, "io_write8", [address >>> 0, value]);
      },
      io_write16(address, value) {
        world.record(instance, "io_write16", [address >>> 0, value]);
      },
      m68k_trap(c, pc, reason) {
        let text = "";
        for (let i = reason; u8()[i] !== 0 && text.length < 200; i++) text += String.fromCharCode(u8()[i]);
        world.record(instance, "trap", [c, pc >>> 0, JSON.stringify(text)]);
        throw new TrapSignal();
      },
      memcmp(a, b, n) {
        let result = 0;
        for (let i = 0; i < n && result === 0; i++) result = Math.sign(u8()[a + i] - u8()[b + i]);
        world.record(instance, "memcmp", [n, result]);
        return result;
      },
      ram_FFEA70(c) {
        world.record(instance, "ram_FFEA70", [c]);
      },
      z80_read8(z, address) {
        world.record(instance, "z80_read8", [z, address]);
        return world.z80Memory[address & 0xffff];
      },
      z80_write8(z, address, value) {
        world.record(instance, "z80_write8", [z, address, value]);
        world.z80Memory[address & 0xffff] = value;
      },
      z80_trap(z, format, args) {
        world.record(instance, "z80_trap", [z, ...variadic(format, args)]);
        throw new TrapSignal();
      },
      test_vlog(format, args) {
        world.record(instance, "test_vlog", variadic(format, args));
      },
    };
    return table[name] ?? ((...args) => {
      world.record(instance, name, args);
      return 0;
    });
  }
}

function instantiate(bytes, world, rom) {
  const module = new WebAssembly.Module(bytes);
  const { memorySize, tableSize } = dylinkMemoryInfo(module);
  const memory = new WebAssembly.Memory({ initial: Math.ceil((MEMORY_BASE + memorySize) / PAGE) + 1 });
  const table = new WebAssembly.Table({ element: "anyfunc", initial: TABLE_BASE + tableSize });
  const stackPointer = new WebAssembly.Global({ value: "i32", mutable: true }, STACK_TOP);
  const instance = { memory, table, stackPointer, tableSize };
  const addresses = { ram: RAM, rom: ROM, rom_size: ROM_SIZE_ADDRESS };
  const env = {
    memory,
    __indirect_function_table: table,
    __stack_pointer: stackPointer,
    __memory_base: new WebAssembly.Global({ value: "i32", mutable: false }, MEMORY_BASE),
    __table_base: new WebAssembly.Global({ value: "i32", mutable: false }, TABLE_BASE),
  };
  const got = { "GOT.mem": {} };
  for (const entry of WebAssembly.Module.imports(module)) {
    if (entry.module === "GOT.mem") {
      if (!(entry.name in addresses)) throw new Error(`unknown data import ${entry.name}`);
      got["GOT.mem"][entry.name] = new WebAssembly.Global({ value: "i32", mutable: true }, addresses[entry.name]);
    } else if (entry.module === "env" && entry.kind === "function") {
      env[entry.name] = world.imports(instance, entry.name);
    } else if (!(entry.module === "env" && entry.name in env)) {
      throw new Error(`unexpected import ${entry.module}.${entry.name}`);
    }
  }
  instance.wasm = new WebAssembly.Instance(module, { env, ...got });
  instance.u8 = new Uint8Array(memory.buffer);
  instance.dv = new DataView(memory.buffer);
  instance.u8.set(rom, ROM);
  instance.dv.setUint32(ROM_SIZE_ADDRESS, rom.length, true);
  instance.wasm.exports.__wasm_apply_data_relocs?.();
  instance.wasm.exports.__wasm_call_ctors?.();
  return instance;
}

function dataAddress(instance, name) {
  const global = instance.wasm.exports[name];
  return global instanceof WebAssembly.Global ? MEMORY_BASE + global.value : null;
}

// The function a table index written by the module's relocations names, or null.
function tableFunction(instance, index) {
  if (index < TABLE_BASE || index >= TABLE_BASE + instance.tableSize) return null;
  return instance.table.get(index);
}

function functab(instance) {
  const at = dataAddress(instance, "m68k_functab");
  const lengthAt = dataAddress(instance, "m68k_functab_len");
  if (at === null || lengthAt === null) return null;
  const entries = [];
  for (let i = 0; i < instance.dv.getUint32(lengthAt, true); i++) {
    const address = instance.dv.getUint32(at + FUNCTAB_ENTRY * i, true);
    entries.push({ address, fn: tableFunction(instance, instance.dv.getUint32(at + FUNCTAB_ENTRY * i + 4, true)) });
  }
  return entries;
}

// The Z80 image descriptor, with its pointers followed: what the platform reads of it.
function z80Image(instance) {
  const at = dataAddress(instance, "z80_driver_image");
  if (at === null) return null;
  const dv = instance.dv;
  const size = dv.getUint16(at + IMAGE_SIZE, true);
  const count = dv.getUint32(at + IMAGE_COUNT, true);
  const bytesAt = dv.getUint32(at + IMAGE_BYTES, true);
  const rangesAt = dv.getUint32(at + IMAGE_RANGES, true);
  return {
    fields: [dv.getUint16(at + IMAGE_BASE, true), size, dv.getUint16(at + IMAGE_CODE_END, true), count],
    bytes: instance.u8.slice(bytesAt, bytesAt + size),
    ranges: instance.u8.slice(rangesAt, rangesAt + 4 * count),
    descriptor: at,
    run: tableFunction(instance, dv.getUint32(at + IMAGE_RUN, true)),
  };
}

function sameImage(a, b) {
  return a !== null && b !== null && a.run !== null && b.run !== null
    && a.fields.join() === b.fields.join() && same(a.bytes, b.bytes) && same(a.ranges, b.ranges);
}

function same(a, b) {
  if (a === null || b === null || a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
  return true;
}

function makeState(address, index, seed, patches) {
  const random = mulberry32(Math.imul(address, 0x9e3779b1) ^ Math.imul(index + 1, 0x85ebca6b) ^ seed);
  const u32 = () => Math.floor(random() * 4294967296) >>> 0;
  const pick = (choices) => choices[Math.floor(random() * choices.length)];
  const cpu = new Uint8Array(CPU_SIZE);
  const dv = new DataView(cpu.buffer);
  for (let i = 0; i < 8; i++) {
    const kind = pick(["small", "word", "full", "full"]);
    dv.setUint32(D + 4 * i, kind === "small" ? u32() & 0xff : kind === "word" ? u32() & 0xffff : u32(), true);
  }
  for (let i = 0; i < 8; i++) {
    const kind = i === 7 ? "stack" : pick(["ram", "ram", "ram", "rom", "full"]);
    const value = kind === "stack" ? 0xffff8000 + (u32() & 0x7ffe)
      : kind === "ram" ? 0xffff0000 + (u32() & 0xfffe)
      : kind === "rom" ? u32() & 0x3ffffe
      : u32();
    dv.setUint32(A + 4 * i, value >>> 0, true);
  }
  dv.setUint32(PC, address, true);
  dv.setUint32(USP, 0xffff0000 + (u32() & 0xfffe), true);
  for (let i = 0; i < 5; i++) cpu[FLAGS + i] = u32() & 1;
  cpu[IMASK] = u32() & 7;
  cpu[S] = u32() & 1;
  cpu[IRQ] = u32() & 7;
  const cycles = BigInt(u32() & 0x3fffffff);
  dv.setBigInt64(CYCLES, cycles, true);
  dv.setBigInt64(CYCLE_END, cycles + BigInt(u32() % 4000), true);
  dv.setBigInt64(PENDING, BigInt(u32() % 200), true);
  dv.setBigInt64(REFRESH, cycles + BigInt((u32() % 4000) - 2000), true);
  dv.setUint32(INSN_PC, u32() & 0xffffff, true);
  dv.setUint32(JUMP_FROM, u32() & 0xffffff, true);
  cpu[JUMP_KIND] = u32() & 0xff;
  const ram = new Uint8Array(RAM_SIZE);
  const words = new Uint32Array(ram.buffer);
  for (let i = 0; i < words.length; i++) words[i] = u32();
  if (index % 2 === 1) for (const patch of patches) ram.set(patch.bytes, patch.address & 0xffff);
  return { cpu, ram, seed: u32() };
}

function makeZ80State(entry, index, seed) {
  const random = mulberry32(Math.imul(entry + 0x10000, 0x9e3779b1) ^ Math.imul(index + 1, 0x85ebca6b) ^ seed);
  const u32 = () => Math.floor(random() * 4294967296) >>> 0;
  const z = new Uint8Array(Z80_SIZE);
  const dv = new DataView(z.buffer);
  for (let i = 0; i < Z80_IX; i++) z[i] = u32() & 0xff;
  for (let at = Z80_IX; at < Z80_I; at += 2) dv.setUint16(at, u32() & 0xffff, true);
  dv.setUint16(Z80_PC, entry, true);
  z[Z80_I] = u32() & 0xff;
  z[Z80_I + 1] = u32() & 0xff;
  for (let at = Z80_IFF1; at < Z80_IFF1 + 7; at++) z[at] = random() < 0.15 ? 1 : 0;
  const cycles = BigInt(u32() & 0x3fffffff);
  dv.setBigInt64(Z80_CYCLES, cycles, true);
  dv.setBigInt64(Z80_BUDGET_END, cycles + BigInt(u32() % 3000), true);
  dv.setUint32(Z80_IMAGE, 0, true);
  dv.setUint32(Z80_RUN, 0, true);
  return { z, seed: u32() };
}

function finish(instance, world, call, state, stateSize) {
  instance.stackPointer.value = STACK_TOP;
  world.begin(state.seed, state.at, stateSize);
  let outcome = "return";
  try {
    call();
  } catch (error) {
    if (error instanceof TrapSignal) outcome = "trap";
    else if (error instanceof BudgetSignal) outcome = "budget";
    else if (error instanceof WebAssembly.RuntimeError) outcome = `wasm:${error.message}`;
    else if (error instanceof RangeError) outcome = "stack";
    else throw error;
  }
  const stackRestored = outcome !== "return" || instance.stackPointer.value === STACK_TOP;
  return {
    outcome, log: world.log, calls: world.calls, stackRestored,
    cpu: instance.u8.slice(state.at, state.at + stateSize),
    ram: state.at === CPU ? instance.u8.slice(RAM, RAM + RAM_SIZE) : world.z80Memory.slice(),
  };
}

function run(instance, world, fn, state) {
  instance.u8.set(state.cpu, CPU);
  instance.u8.set(state.ram, RAM);
  return finish(instance, world, () => fn(CPU), { at: CPU, seed: state.seed }, CPU_SIZE);
}

function runZ80(instance, world, image, state) {
  instance.u8.set(state.z, Z80);
  return finish(instance, world, () => image.run(Z80), { at: Z80, seed: state.seed }, Z80_SIZE);
}

function difference(a, b) {
  if (a.outcome !== b.outcome) return "outcome";
  if (a.log.length !== b.log.length) return "calls";
  for (let i = 0; i < a.log.length; i++) if (a.log[i] !== b.log[i]) return "calls";
  if (!same(a.cpu, b.cpu)) return "cpu";
  if (!same(a.ram, b.ram)) return "ram";
  if (!a.stackRestored || !b.stackRestored) return "stack-pointer";
  return null;
}

function main() {
  const config = JSON.parse(fs.readFileSync(process.argv[2], "utf8"));
  const started = process.hrtime.bigint();
  const elapsed = () => Number(process.hrtime.bigint() - started) / 1e9;
  const rom = new Uint8Array(ROM_MAX).fill(0xff);
  const romBytes = fs.readFileSync(config.rom);
  rom.set(romBytes.subarray(0, ROM_MAX));
  const romImage = rom.subarray(0, Math.min(romBytes.length, ROM_MAX));
  const patches = (config.ramPatches ?? []).map((p) => ({ address: p.address, bytes: fs.readFileSync(p.file) }));
  const world = new World(config.budget ?? 400);

  const referenceBytes = fs.readFileSync(config.reference);
  const candidateBytes = fs.readFileSync(config.candidate);
  const exportNames = (bytes) => WebAssembly.Module.exports(new WebAssembly.Module(bytes)).map((e) => `${e.kind}:${e.name}`).sort();
  const importNames = (bytes) => WebAssembly.Module.imports(new WebAssembly.Module(bytes)).map((e) => `${e.module}.${e.kind}:${e.name}`).sort();
  const report = {
    exportsEqual: JSON.stringify(exportNames(referenceBytes)) === JSON.stringify(exportNames(candidateBytes)),
    importsEqual: JSON.stringify(importNames(referenceBytes)) === JSON.stringify(importNames(candidateBytes)),
  };
  const reference = instantiate(referenceBytes, world, romImage);
  const candidate = instantiate(candidateBytes, world, romImage);
  const romHash = hashBytes(reference.u8.subarray(ROM, ROM + ROM_MAX));
  const referenceTab = functab(reference) ?? [];
  const candidateTab = functab(candidate) ?? [];
  report.functabEqual = referenceTab.length > 0 && referenceTab.length === candidateTab.length
    && referenceTab.every((e, i) => e.address === candidateTab[i].address && e.fn !== null && candidateTab[i].fn !== null);
  const referenceImage = z80Image(reference);
  const candidateImage = z80Image(candidate);
  const z80Entries = config.z80Entries ?? [];
  report.z80 = referenceImage !== null;
  report.z80ImageEqual = referenceImage === null ? candidateImage === null : sameImage(referenceImage, candidateImage);
  report.loadSeconds = Number(elapsed().toFixed(1));

  const functions = report.functabEqual ? referenceTab.map((e, i) => ({
    name: e.address.toString(16).toUpperCase().padStart(6, "0"), address: e.address, reference: e.fn, candidate: candidateTab[i].fn,
  })) : [];
  const runs = new Map(functions.map((f) => [f.name, 0]));
  const outcomes = {};
  const mismatches = [];
  const mismatchKinds = {};
  let total = 0;
  let calls = 0;
  let z80Runs = 0;
  const z80Reached = new Set();
  const compare = (name, state, expected, actual) => {
    const kind = difference(expected, actual);
    total++;
    calls += expected.calls;
    const outcome = expected.outcome.startsWith("wasm:") ? "wasm-trap" : expected.outcome;
    outcomes[outcome] = (outcomes[outcome] ?? 0) + 1;
    if (kind) {
      mismatchKinds[kind] = (mismatchKinds[kind] ?? 0) + 1;
      if (mismatches.length < 20 && !mismatches.some((m) => m.function === name)) {
        mismatches.push({ function: name, state, kind });
      }
    }
  };
  const runZ80Round = (index) => {
    if (!report.z80ImageEqual || referenceImage === null || z80Entries.length === 0) return;
    for (let k = 0; k < (config.z80PerRound ?? 64); k++) {
      const listed = z80Entries[(index * (config.z80PerRound ?? 64) + k) % z80Entries.length];
      // Every eighth run starts at an arbitrary address, which mostly takes the default
      // arm: z80_trap with its variadic argument.
      const entry = k % 8 === 7 ? Math.imul(listed + index + 1, 0x9e3779b1) >>> 16 : listed;
      const state = makeZ80State(entry, index, config.seed);
      const expected = runZ80(reference, world, referenceImage, state);
      const actual = runZ80(candidate, world, candidateImage, state);
      if (expected.outcome === "return") z80Reached.add(entry);
      z80Runs++;
      compare(`z80:${entry.toString(16).toUpperCase().padStart(4, "0")}`, index, expected, actual);
    }
  };
  const maxStates = config.maxStates ?? 1000000;
  const order = functions.map((f, i) => [f, mulberry32(i ^ config.seed)()]).sort((a, b) => a[1] - b[1]).map(([f]) => f);
  outer: for (let index = 0; index < maxStates; index++) {
    runZ80Round(index);
    for (const f of order) {
      if (elapsed() > config.seconds && index > 0) break outer;
      const state = makeState(f.address, index, config.seed, patches);
      const expected = run(reference, world, f.reference, state);
      const actual = run(candidate, world, f.candidate, state);
      runs.set(f.name, runs.get(f.name) + 1);
      compare(f.name, index, expected, actual);
    }
  }
  report.romUnchanged = [reference, candidate].every((i) => hashBytes(i.u8.subarray(ROM, ROM + ROM_MAX)) === romHash);
  const counts = [...runs.values()];
  Object.assign(report, {
    functions: functions.length,
    runs: total,
    z80Runs,
    z80EntriesReached: z80Reached.size,
    minStatesPerFunction: Math.min(...counts),
    maxStatesPerFunction: Math.max(...counts),
    runtimeCalls: calls,
    outcomes,
    mismatchingRuns: Object.values(mismatchKinds).reduce((a, b) => a + b, 0),
    mismatchKinds,
    mismatches,
    seconds: Number(elapsed().toFixed(1)),
  });
  process.stdout.write(`${JSON.stringify(report)}\n`);
}

main();
