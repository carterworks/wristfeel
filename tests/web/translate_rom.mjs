// Runs the page's translator (translator/game-module as WebAssembly) in node.
// usage: node translate_rom.mjs TRANSLATOR.wasm ROM OUT
// Exits 1 with the translator's own message when it refuses the ROM.
import { readFileSync, writeFileSync } from "node:fs";
import { performance } from "node:perf_hooks";

const TRANSLATED = 0;

const [translatorPath, romPath, outPath] = process.argv.slice(2);
if (!outPath) {
  console.error("usage: node translate_rom.mjs TRANSLATOR.wasm ROM OUT");
  process.exit(2);
}

const { instance } = await WebAssembly.instantiate(readFileSync(translatorPath), {});
const translator = instance.exports;
const rom = readFileSync(romPath);
const romAddress = translator.rom_buffer(rom.length);
new Uint8Array(translator.memory.buffer, romAddress, rom.length).set(rom);

const started = performance.now();
const status = translator.translate_rom();
const seconds = (performance.now() - started) / 1000;
// The view is made after the call: the memory grows during it, which detaches older ones.
const output = new Uint8Array(
  translator.memory.buffer, translator.output_pointer(), translator.output_length());

if (status !== TRANSLATED) {
  console.error(new TextDecoder().decode(output));
  process.exit(1);
}
writeFileSync(outPath, output);
console.log(`translate_seconds=${seconds.toFixed(2)} module_bytes=${output.length} `
  + `memory_mb=${Math.round(translator.memory.buffer.byteLength / 2 ** 20)}`);
