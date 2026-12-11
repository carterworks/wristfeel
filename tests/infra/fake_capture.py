#!/usr/bin/env python3
"""Stands in for refemu and ristar-headless in check-test-infra: a run directory
(hashes.txt, frames/NNNNNN.ppm) computed from the movie's bytes, in milliseconds.

FAKE_LOG=FILE appends `<argv0 name> <movie>` per run, so a test counts reference
runs.  FAKE_DIFF=<n,n,...> changes those frames' pixels (a game change)."""
import os
import sys
import zlib
from pathlib import Path

WIDTH, HEIGHT = 8, 4


def main(argv):
    options = {}
    flags = set()
    i = 0
    while i < len(argv):
        if argv[i] == "--z80-held":
            flags.add("held")
            i += 1
            continue
        options[argv[i]] = argv[i + 1]
        i += 2
    movie = Path(options["--movie"]).read_bytes()
    frames = int(options["--frames"])
    out = Path(options["--out"])
    out.mkdir(parents=True, exist_ok=True)
    (out / "frames").mkdir(exist_ok=True)
    diff = {int(n) for n in os.environ.get("FAKE_DIFF", "").split(",") if n}
    if os.environ.get("FAKE_LOG"):
        with open(os.environ["FAKE_LOG"], "a") as log:
            log.write(f"{Path(sys.argv[0]).name} {Path(options['--movie']).stem}\n")
    with open(out / "hashes.txt", "w") as hashes:
        hashes.write("# frame fb ram vram cram vsram regs\n")
        for frame in range(frames):
            seed = zlib.crc32(movie + frame.to_bytes(4, "big"))
            pixels = bytearray((seed >> (8 * (k % 4))) & 0xFF for k in range(WIDTH * HEIGHT * 3))
            if frame in diff and "game" in Path(sys.argv[0]).name:
                for k in range(0, len(pixels), 3):
                    pixels[k] ^= 0xFF
            fb = zlib.crc32(bytes(pixels))
            hashes.write(f"{frame} {fb:08x} 0 0 0 0 0\n")
            if options.get("--frame-every") == "1":
                (out / "frames" / f"{frame:06d}.ppm").write_bytes(
                    b"P6\n%d %d\n255\n" % (WIDTH, HEIGHT) + bytes(pixels))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
