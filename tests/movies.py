#!/usr/bin/env python3
"""Replay the movies: the exact build must match tests/movies.sha256, and the hand-written
functions must match the original code, in picture, memory, registers and sound of every frame.

Without --all, only the short movies run. --record rewrites tests/movies.sha256."""

import argparse
import hashlib
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
GOLDEN = ROOT / "tests" / "movies.sha256"
QUICK_FRAMES = 9000
EXACT, DECOMP, REFERENCE = "ristar-headless", "ristar-decomp-headless", "ristar-reference"


def frame_count(movie):
    with movie.open() as lines:
        return int(next(line for line in lines if line.startswith("# frames:")).split()[2])


def replay(binary, movie, name):
    """Return (sha256 of the frame hashes and the sound, frame hash file)."""
    out = ROOT / "build" / "movies" / binary / name
    out.mkdir(parents=True, exist_ok=True)
    wav = out / "sound.wav"
    result = subprocess.run(
        [
            ROOT / "build" / binary,
            "--rom",
            ROOT / "rom" / "ristar.md",
            "--movie",
            movie,
            "--frames",
            str(frame_count(movie)),
            "--out",
            out,
            "--wav",
            wav,
        ],
        cwd=out,
        capture_output=True,
        text=True,
    )
    if result.returncode:
        raise RuntimeError("%s exited with %d: %s" % (binary, result.returncode, result.stderr[-500:]))
    hashes = out / "hashes.txt"
    with wav.open("rb") as sound:
        digest = hashlib.file_digest(sound, "sha256")
    digest.update(hashes.read_bytes())
    wav.unlink()
    return digest.hexdigest(), hashes


def first_difference(left, right):
    left, right = left.read_text().splitlines(), right.read_text().splitlines()
    columns = left[0].lstrip("# ").split()
    for a, b in zip(left[1:], right[1:], strict=False):
        if a != b:
            differing = [c for c, x, y in zip(columns, a.split(), b.split(), strict=False) if x != y]
            return "from frame %s in %s" % (a.split()[0], ", ".join(differing))
    return "in frame count" if len(left) != len(right) else "in sound only"


def check(name, movie, golden):
    try:
        if replay(EXACT, movie, name)[0] != golden.get(name):
            return "the exact build differs from tests/movies.sha256"
        decomp, decomp_hashes = replay(DECOMP, movie, name)
        reference, reference_hashes = replay(REFERENCE, movie, name)
        if decomp != reference:
            return "hand-written code differs from the original %s" % first_difference(reference_hashes, decomp_hashes)
    except (RuntimeError, StopIteration) as error:
        return str(error) or "no '# frames: N' line"
    return None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--all", action="store_true")
    parser.add_argument("--record", action="store_true")
    parser.add_argument("--jobs", type=int, default=4)
    options = parser.parse_args()

    root = ROOT / "movies"
    longest_first = sorted(sorted(root.rglob("*.txt")), key=frame_count, reverse=True)
    movies = {str(path.relative_to(root).with_suffix("")): path for path in longest_first}
    if not options.all and not options.record:
        movies = {name: path for name, path in movies.items() if "/" not in name and frame_count(path) <= QUICK_FRAMES}
    with ThreadPoolExecutor(options.jobs) as pool:
        if options.record:
            digests = pool.map(lambda item: replay(EXACT, item[1], item[0])[0], movies.items())
            GOLDEN.write_text(
                "".join(
                    sorted(
                        ("%s  %s\n" % pair for pair in zip(digests, movies, strict=True)),
                        key=lambda line: line.split()[1],
                    )
                )
            )
            return
        golden = dict(reversed(line.split()) for line in GOLDEN.read_text().splitlines())
        failures = 0
        for name, problem in zip(movies, pool.map(lambda item: check(*item, golden), movies.items()), strict=True):
            if problem:
                failures += 1
                print("%s: %s" % (name, problem))
    if failures:
        sys.exit("FAIL: movies, %d of %d" % (failures, len(movies)))
    print("PASS: movies, %d movies, %d frames" % (len(movies), sum(map(frame_count, movies.values()))))


if __name__ == "__main__":
    main()
