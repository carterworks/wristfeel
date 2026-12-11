#!/usr/bin/env python3
"""Evidence for the owner: side-by-side videos of the game against the reference
emulator and a WAV of the game's own sound, written to local/evidence/.

usage: evidence.py --game HEADLESS --reference REFEMU --rom ROM --out DIR --work DIR
                   [--movie NAME ...] [--no-wav]

local/ survives every make target; build/ does not, so the outputs are refused
anywhere under a build/ directory. The per-frame pictures (several GB for the
long movies) go to --work and are deleted movie by movie."""

import argparse
import hashlib
import json
import math
import os
import shutil
import struct
import subprocess
import sys
import wave
from datetime import datetime
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from frame_pictures import load_frame, load_ppm  # noqa: E402

DEFAULT_MOVIES = ("idle", "level1", "round1_long", "user_round1_clear")
WAV_MOVIE = "round1_long"
WAV_FRAMES = 7200
FRAME_WIDTH = 320
FRAME_HEIGHT = 224
GAP = 2
FPS = 60
FFMPEG_THREADS = "4"


def fail(reason):
    print(f"FAIL: evidence {reason}")
    sys.exit(1)


def refuse_build_directory(path):
    resolved = Path(path).resolve()
    if "build" in resolved.parts:
        fail(f"refusing to write evidence under a build/ directory ({resolved}): build/ is disposable; use local/evidence")
    return resolved


def movie_frames(root, movie):
    for line in (root / "movies" / f"{movie}.txt").read_text(encoding="utf-8").splitlines():
        if line.startswith("# frames:"):
            return int(line.split()[2])
    return 3000


def source_commit(root):
    def git(*args):
        return subprocess.run(["git", "-C", str(root), *args], capture_output=True, text=True).stdout.strip()

    commit = git("rev-parse", "--short", "HEAD") or "unknown"
    if git("status", "--porcelain", "--untracked-files=no"):
        commit += " with uncommitted changes in tracked files"
    return commit


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def run_pair(args, movie, frames, work):
    game_dir, reference_dir = work / "game", work / "ref"
    shutil.rmtree(work, ignore_errors=True)
    game_dir.mkdir(parents=True)
    reference_dir.mkdir(parents=True)
    movie_path = str(args.root / "movies" / f"{movie}.txt")
    common = ["--rom", str(args.rom), "--movie", movie_path, "--frames", str(frames), "--frame-every", "1"]
    game_wav = work / "game.wav"
    runs = {
        "game": subprocess.Popen(["nice", "-n", "10", str(args.game), *common, "--out", str(game_dir), "--wav", str(game_wav)],
                                 stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True),
        "reference": subprocess.Popen(["nice", "-n", "10", str(args.reference), *common, "--out", str(reference_dir)],
                                      stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True),
    }
    for name, process in runs.items():
        _, errors = process.communicate()
        if process.returncode != 0:
            fail(f"{movie}: the {name} run exited {process.returncode}: {errors.strip()[-400:]}")
    return game_dir / "frames", reference_dir / "frames", game_wav


def fb_hashes(run_dir):
    hashes = {}
    for line in (run_dir / "hashes.txt").read_text(encoding="utf-8").splitlines():
        fields = line.split()
        if fields and not line.startswith("#"):
            hashes[int(fields[0])] = fields[1]
    return hashes


def padded(path):
    width, height, _ = load_ppm(path)
    if (width, height) == (FRAME_WIDTH, FRAME_HEIGHT):
        return None
    return load_frame(path)


def differing_frames(movie, game_frames, reference_frames, frames):
    """Frames whose pictures differ. A picture smaller than 320x224 (the
    reference's start-up frames in the 256x192 mode) is compared padded with
    black at the top left, as tools/frame_pictures.py does, and rewritten so
    padded, so that the video never changes size."""
    differing, resized = [], 0
    for frame in range(frames):
        name = f"{frame:06d}.ppm"
        game, reference = game_frames / name, reference_frames / name
        if not game.is_file() or not reference.is_file():
            fail(f"{movie}: frame {frame} missing ({game if not game.is_file() else reference})")
        game_bytes, reference_bytes = game.read_bytes(), reference.read_bytes()
        if game_bytes == reference_bytes:
            continue
        pictures = []
        for path in (game, reference):
            pixels = padded(path)
            if pixels is not None:
                resized += 1
                path.write_bytes(b"P6\n%d %d\n255\n" % (FRAME_WIDTH, FRAME_HEIGHT) + pixels)
            pictures.append(load_frame(path))
        if pictures[0] != pictures[1]:
            differing.append(frame)
    return differing, resized


def hash_differences(work, frames):
    game, reference = fb_hashes(work / "game"), fb_hashes(work / "ref")
    return sum(1 for frame in range(frames) if game.get(frame) is None or game.get(frame) != reference.get(frame))


def encode_video(path, game_frames, reference_frames, game_wav):
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        return "ffmpeg is not on PATH in the dev shell"
    partial = path.with_name(path.name + ".partial.mp4")
    command = [
        "nice", "-n", "10", ffmpeg, "-hide_banner", "-loglevel", "error", "-nostdin", "-y",
        "-framerate", str(FPS), "-start_number", "0", "-i", str(game_frames / "%06d.ppm"),
        "-framerate", str(FPS), "-start_number", "0", "-i", str(reference_frames / "%06d.ppm"),
        "-i", str(game_wav),
        "-filter_complex",
        f"[0:v]pad={FRAME_WIDTH + GAP}:{FRAME_HEIGHT}:0:0:black[left];"
        f"[1:v]pad={FRAME_WIDTH + GAP}:{FRAME_HEIGHT}:{GAP}:0:black[right];"
        f"[left][right]hstack=inputs=2:shortest=1[v]",
        "-map", "[v]", "-map", "2:a", "-r", str(FPS),
        "-c:v", "libx264", "-preset", "medium", "-crf", "18", "-pix_fmt", "yuv420p", "-threads", FFMPEG_THREADS,
        "-c:a", "aac", "-b:a", "192k", "-shortest",
        "-movflags", "+faststart", str(partial),
    ]
    result = subprocess.run(command, capture_output=True, text=True)
    if result.returncode != 0:
        partial.unlink(missing_ok=True)
        fail(f"ffmpeg failed for {path.name}: {result.stderr.strip()[-400:]}")
    partial.replace(path)
    return None


def video_frame_count(path):
    ffprobe = shutil.which("ffprobe")
    if not ffprobe:
        return None
    result = subprocess.run(
        [ffprobe, "-v", "error", "-select_streams", "v:0", "-count_packets",
         "-show_entries", "stream=nb_read_packets,width,height", "-of", "json", str(path)],
        capture_output=True, text=True)
    if result.returncode != 0:
        return None
    stream = json.loads(result.stdout)["streams"][0]
    return int(stream["nb_read_packets"]), int(stream["width"]), int(stream["height"])


def wav_facts(path):
    with wave.open(str(path), "rb") as w:
        rate, channels, width, count = w.getframerate(), w.getnchannels(), w.getsampwidth(), w.getnframes()
        data = w.readframes(count)
    samples = struct.unpack(f"<{len(data) // 2}h", data) if width == 2 else ()
    rms = math.sqrt(sum(s * s for s in samples) / len(samples)) if samples else 0.0
    dbfs = 20 * math.log10(rms / 32768) if rms else float("-inf")
    return {"rate": rate, "channels": channels, "bits": 8 * width, "seconds": round(count / rate, 2),
            "rms_dbfs": round(dbfs, 1)}


def make_video(args, movie, manifest):
    frames = movie_frames(args.root, movie)
    work = args.work / movie
    print(f"evidence: {movie}: running the game and the reference for {frames} frames", flush=True)
    game_frames, reference_frames, game_wav = run_pair(args, movie, frames, work)
    differing, resized = differing_frames(movie, game_frames, reference_frames, frames)
    hash_differing = hash_differences(work, frames)
    name = f"{movie}_side_by_side.mp4"
    missing = encode_video(args.out / name, game_frames, reference_frames, game_wav)
    shutil.rmtree(work)
    first = f", first at frame {differing[0]}" if differing else ""
    facts = (f"{frames} frames, differing_frames={len(differing)}{first}, fb hash differences={hash_differing}, "
             f"start-up pictures padded to 320x224={resized}")
    if missing:
        print(f"evidence: {name}: NOT made ({missing}); {facts}")
        return 0, len(differing) + hash_differing
    probed = video_frame_count(args.out / name)
    print(f"evidence: {name}: {facts}"
          + (f"; the file holds {probed[0]} video frames of {probed[1]}x{probed[2]}" if probed else ""), flush=True)
    manifest[name] = {
        "kind": "video", "movie": f"movies/{movie}.txt", "frames": frames, "differing_frames": len(differing),
        "fb_hash_differences": hash_differing, "padded_start_up_pictures": resized,
        "first_differing_frame": differing[0] if differing else None, "commit": args.commit,
        "made": datetime.now().isoformat(timespec="seconds"), "video_frames": probed[0] if probed else None,
        "bytes": (args.out / name).stat().st_size,
    }
    return 1, len(differing) + hash_differing


def make_wav(args, manifest):
    name = f"{WAV_MOVIE}_2min.wav"
    work = args.work / "wav"
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    partial = args.out / (name + ".partial")
    result = subprocess.run(
        ["nice", "-n", "10", str(args.game), "--rom", str(args.rom), "--movie", str(args.root / "movies" / f"{WAV_MOVIE}.txt"),
         "--frames", str(WAV_FRAMES), "--out", str(work / "run"), "--wav", str(partial)],
        stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
    shutil.rmtree(work)
    if result.returncode != 0:
        partial.unlink(missing_ok=True)
        fail(f"{name}: the game exited {result.returncode}: {result.stderr.strip()[-400:]}")
    partial.replace(args.out / name)
    facts = wav_facts(args.out / name)
    print(f"evidence: {name}: {facts['seconds']} s, {facts['rate']} Hz, {facts['channels']} channels, "
          f"{facts['bits']} bit, {facts['rms_dbfs']} dBFS RMS", flush=True)
    manifest[name] = {"kind": "wav", "movie": f"movies/{WAV_MOVIE}.txt", "frames": WAV_FRAMES, "commit": args.commit,
                      "made": datetime.now().isoformat(timespec="seconds"), **facts,
                      "sha256": sha256(args.out / name)}


def readme(manifest):
    lines = [
        "local/evidence - evidence made for the owner by ./dev evidence (tools/evidence.py).",
        "",
        "local/ is gitignored and no make target removes or writes anything in it (./dev check-local-kept),",
        "so a ./dev clean keeps these files. Everything here can be made again from the repository and the ROM.",
        "",
        "Regenerate (from the repository root; takes several minutes, mostly the two long movies):",
        "  ./dev evidence                                # every file below",
        "  ./dev evidence EVIDENCE_MOVIES=level1 EVIDENCE_WAV=0   # one video only (names space-separated)",
        "  EVIDENCE_OUT=<dir> writes elsewhere (never under build/: refused).",
        "",
        "Videos (<movie>_side_by_side.mp4): 644x224, 60 frames a second, H.264.",
        "  LEFT half: the game, build/ristar-headless (the static translation, the same code ./play runs),",
        "  in the sound configuration (the Z80 runs the translated sound driver), fed the movie's inputs.",
        "  RIGHT half: the reference emulator (build/oracle/refemu), fed the same inputs.",
        "  A 2-pixel black bar separates them. The audio track is the game's own sound from the same run.",
        "  What to expect: the game is frame-identical to the reference on these movies, so the two halves",
        "  show the same picture on every frame. differing_frames below counts the frames whose pictures",
        "  (the raw 320x224 frames, before video compression) are not byte-identical; it is expected to be 0.",
        "  Compression may make the halves look very slightly different; the count is taken before it.",
        "  The reference's first picture (frame 0, before the game sets its screen mode) is 256x192; it is",
        "  compared and shown padded with black to 320x224 (both are black). fb hash differences counts the",
        "  frames whose framebuffer hash (hashes.txt, the measure of ./dev check-ref-pictures) differs.",
        "",
        "WAV (round1_long_2min.wav): the game's own sound output (build/ristar-headless --wav), the first",
        f"  {WAV_FRAMES} frames (two minutes) of movies/round1_long.txt, 48 kHz 16-bit stereo.",
        "",
        "Files:",
    ]
    for name in sorted(manifest):
        entry = manifest[name]
        lines.append(f"  {name}")
        lines.append(f"    movie {entry['movie']}, {entry['frames']} frames; made {entry['made']} from commit {entry['commit']}")
        if entry["kind"] == "video":
            first = entry["first_differing_frame"]
            lines.append(f"    differing_frames={entry['differing_frames']}, fb hash differences={entry['fb_hash_differences']}"
                         + (f" (first at frame {first})" if first is not None else " (two identical halves)")
                         + f"; {entry['video_frames']} video frames, {entry['bytes']} bytes")
        else:
            lines.append(f"    {entry['seconds']} s, {entry['rate']} Hz, {entry['channels']} channels, {entry['bits']} bit,"
                         f" {entry['rms_dbfs']} dBFS RMS; sha256 {entry['sha256']}")
    lines.append("")
    lines.append("movies/user_round1_clear.txt is the owner's own play-through of round 1-1 (2026-12-10),")
    lines.append("extended with an idle pad; the other movies are scripted (movies/*.script.txt).")
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--game", type=Path, required=True)
    parser.add_argument("--reference", type=Path, required=True)
    parser.add_argument("--rom", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--work", type=Path, required=True)
    parser.add_argument("--movie", action="append")
    parser.add_argument("--no-wav", action="store_true")
    args = parser.parse_args()
    args.root = Path(__file__).resolve().parent.parent
    args.out = refuse_build_directory(args.out)
    args.work = args.work.resolve()
    if args.out == args.work or args.work in args.out.parents or args.out in args.work.parents:
        fail(f"--out {args.out} and --work {args.work} must not contain each other")
    movies = args.movie or list(DEFAULT_MOVIES)
    for movie in movies:
        if not (args.root / "movies" / f"{movie}.txt").is_file():
            fail(f"no movie movies/{movie}.txt")
    for program in (args.game, args.reference):
        if not os.access(program, os.X_OK):
            fail(f"{program} is missing; run ./dev build and ./dev oracle")
    args.commit = source_commit(args.root)
    args.out.mkdir(parents=True, exist_ok=True)
    manifest_path = args.out / "manifest.json"
    manifest = json.loads(manifest_path.read_text()) if manifest_path.is_file() else {}

    videos = differing = wavs = 0
    for movie in movies:
        made, count = make_video(args, movie, manifest)
        videos += made
        differing += count
        manifest_path.write_text(json.dumps(manifest, indent=1, sort_keys=True) + "\n")
    if not args.no_wav:
        make_wav(args, manifest)
        wavs = 1
    manifest_path.write_text(json.dumps(manifest, indent=1, sort_keys=True) + "\n")
    (args.out / "README.txt").write_text(readme(manifest), encoding="utf-8")
    shutil.rmtree(args.work, ignore_errors=True)
    verdict = "PASS" if differing == 0 and videos == len(movies) else "FAIL"
    print(f"{verdict}: evidence videos={videos} wavs={wavs} differing_frames={differing} out={args.out}")
    sys.exit(0 if verdict == "PASS" else 1)


main()
