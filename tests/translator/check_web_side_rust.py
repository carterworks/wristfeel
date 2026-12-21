#!/usr/bin/env python3
"""check-web-side-rust: the Rust emitter's side module runs the game frame for frame like native.

The same check as check-web-side-emcc (tests/web/check_web_side_emcc.py, reused unchanged:
the boundary between the modules, then every frame's picture, RAM, VRAM, CRAM, VSRAM and
register hashes of the movies it replays against build/ristar-headless), with the side
module ristar-wasm-emit built from build/gen in place of the one emcc built.

Usage: python3 tests/translator/check_web_side_rust.py MODULE
"""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests" / "web"))
import check_web_side_emcc as side  # noqa: E402

NAME = "check-web-side-rust"


def main():
    if len(sys.argv) != 2:
        print(f"usage: {sys.argv[0]} MODULE")
        return 2
    side.GAME_WASM = Path(sys.argv[1]).resolve()
    side.RUNS = ROOT / "build" / "web-run" / "web-side-rust"
    try:
        side.require_inputs()
        side_imports, main_imports = side.check_boundary()
        print("boundary side_imports=%d main_imports=%d resolved" % (side_imports, main_imports))
        side.shutil.rmtree(side.RUNS, ignore_errors=True)
        side.RUNS.mkdir(parents=True)
        equal = sum(side.check_movie(movie, frames) for movie, frames in side.MOVIES)
    except side.CheckFailure as failure:
        print("FAIL: %s %s" % (NAME, failure))
        return 1
    frames = sum(frames for _, frames in side.MOVIES)
    print("PASS: %s movies=%d frames=%d equal=%d side_imports=%d main_imports=%d module_bytes=%d"
          % (NAME, len(side.MOVIES), frames, equal, side_imports, main_imports,
             side.GAME_WASM.stat().st_size))
    return 0


if __name__ == "__main__":
    sys.exit(main())
