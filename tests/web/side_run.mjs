// Runs the two-module web build in node: the platform main module, with the game
// side module handed to it at start-up, and the game's command line after "--".
// usage: node side_run.mjs MAIN.mjs GAME.wasm -- --rom ... --movie ... --frames N --out DIR
import path from "node:path";
import { pathToFileURL } from "node:url";

const GAME_MODULE_NAME = "ristar-game.wasm";

function parse(argv) {
  const separator = argv.indexOf("--");
  if (separator !== 2) {
    console.error("usage: node side_run.mjs MAIN.mjs GAME.wasm -- GAME_ARGS...");
    process.exit(2);
  }
  return {
    mainJs: path.resolve(argv[0]),
    gameWasm: path.resolve(argv[1]),
    gameArgs: argv.slice(separator + 1),
  };
}

const { mainJs, gameWasm, gameArgs } = parse(process.argv.slice(2));
const { default: createRistarMain } = await import(pathToFileURL(mainJs).href);

// dynamicLibraries are loaded while the main module is instantiated, before the
// file system or main() exist, so the loader reaches the game module through
// locateFile: a path here, a blob: URL of the translator's bytes in a browser.
await createRistarMain({
  arguments: gameArgs,
  dynamicLibraries: [GAME_MODULE_NAME],
  locateFile: (name, prefix) => (name === GAME_MODULE_NAME ? gameWasm : prefix + name),
});
