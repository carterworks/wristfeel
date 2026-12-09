#!/usr/bin/env python3
"""Frame-level evidence for the game against the reference recording.

Reads two run directories written by --frame-every 1 (ours: ristar-headless, reference:
refemu), then writes offset tables, three-panel difference pictures, contact sheets and a
side-by-side video. Python standard library only; ffmpeg is used for the video.
"""

import argparse
import shutil
import struct
import subprocess
import sys
import zlib
from collections import Counter
from pathlib import Path

COLUMNS = ("fb", "ram", "vram", "cram", "vsram", "regs")
TABLE_COLUMNS = ("fb", "cram", "vsram", "vram", "regs")
FRAME_WIDTH = 320
FRAME_HEIGHT = 224
VIDEO_WIDTH = 320
VIDEO_HEIGHT = 224

NONZERO_BYTE = bytes([0] + [1] * 255)

DIGITS = {
    "0": ("01110", "10001", "10011", "10101", "11001", "10001", "01110"),
    "1": ("00100", "01100", "00100", "00100", "00100", "00100", "01110"),
    "2": ("01110", "10001", "00001", "00010", "00100", "01000", "11111"),
    "3": ("11111", "00010", "00100", "00010", "00001", "10001", "01110"),
    "4": ("00010", "00110", "01010", "10010", "11111", "00010", "00010"),
    "5": ("11111", "10000", "11110", "00001", "00001", "10001", "01110"),
    "6": ("00110", "01000", "10000", "11110", "10001", "10001", "01110"),
    "7": ("11111", "00001", "00010", "00100", "01000", "01000", "01000"),
    "8": ("01110", "10001", "10001", "01110", "10001", "10001", "01110"),
    "9": ("01110", "10001", "10001", "01111", "00001", "00010", "01100"),
    " ": ("00000",) * 7,
}


def load_hashes(run_dir):
    frames = {}
    path = Path(run_dir) / "hashes.txt"
    with open(path, "r", encoding="utf-8") as source:
        for line in source:
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            fields = line.split()
            if len(fields) != len(COLUMNS) + 1:
                raise ValueError(f"{path}: bad hashes line {line!r}")
            frames[int(fields[0])] = tuple(value.lower() for value in fields[1:])
    return frames


def load_ppm(path):
    data = Path(path).read_bytes()
    magic, dimensions, maxval, pixels = data.split(b"\n", 3)
    if magic != b"P6" or maxval != b"255":
        raise ValueError(f"{path}: not an 8-bit binary PPM")
    width, height = (int(value) for value in dimensions.split())
    if len(pixels) != width * height * 3:
        raise ValueError(f"{path}: {len(pixels)} pixel bytes for {width}x{height}")
    return width, height, pixels


def load_frame(path):
    width, height, pixels = load_ppm(path)
    if (width, height) == (FRAME_WIDTH, FRAME_HEIGHT):
        return pixels
    if width > FRAME_WIDTH or height > FRAME_HEIGHT:
        raise ValueError(f"{path}: {width}x{height} is larger than {FRAME_WIDTH}x{FRAME_HEIGHT}")
    padded = bytearray(FRAME_WIDTH * FRAME_HEIGHT * 3)
    for row in range(height):
        padded[row * FRAME_WIDTH * 3:(row * FRAME_WIDTH + width) * 3] = \
            pixels[row * width * 3:(row + 1) * width * 3]
    return bytes(padded)


def png_chunk(tag, payload):
    return (struct.pack(">I", len(payload)) + tag + payload
            + struct.pack(">I", zlib.crc32(tag + payload) & 0xFFFFFFFF))


def write_png(path, width, height, pixels):
    stride = width * 3
    raw = bytearray()
    for row in range(height):
        raw.append(0)
        raw += pixels[row * stride:(row + 1) * stride]
    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    data = (b"\x89PNG\r\n\x1a\n" + png_chunk(b"IHDR", header)
            + png_chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + png_chunk(b"IEND", b""))
    Path(path).write_bytes(data)


def new_canvas(width, height, color=(0, 0, 0)):
    pixel = bytes(color)
    return bytearray(pixel * (width * height)), width


def blit(canvas, canvas_width, x, y, pixels, width, height):
    stride = canvas_width * 3
    source_stride = width * 3
    for row in range(height):
        destination = (y + row) * stride + x * 3
        canvas[destination:destination + source_stride] = pixels[row * source_stride:(row + 1) * source_stride]


def draw_text(canvas, canvas_width, x, y, text, scale, color=(255, 255, 255)):
    pen = x
    for character in text:
        glyph = DIGITS.get(character, DIGITS[" "])
        for row, bits in enumerate(glyph):
            for column, bit in enumerate(bits):
                if bit != "1":
                    continue
                for dy in range(scale):
                    for dx in range(scale):
                        offset = ((y + row * scale + dy) * canvas_width + pen + column * scale + dx) * 3
                        canvas[offset:offset + 3] = bytes(color)
        pen += (len(glyph[0]) + 1) * scale


def scale_pixels(pixels, width, height, scale):
    if scale == 1:
        return width, height, pixels
    scaled = bytearray()
    row_bytes = width * 3
    for row in range(height):
        source = pixels[row * row_bytes:(row + 1) * row_bytes]
        expanded = bytearray()
        for column in range(width):
            chunk = source[column * 3:column * 3 + 3]
            expanded += chunk * scale
        scaled += expanded * scale
    return width * scale, height * scale, bytes(scaled)


def diff_pixels(ours, reference, width, height):
    count = 0
    x0 = y0 = None
    x1 = y1 = -1
    mask = bytearray(width * height)
    for y in range(height):
        for x in range(width):
            offset = (y * width + x) * 3
            if ours[offset:offset + 3] == reference[offset:offset + 3]:
                continue
            count += 1
            mask[y * width + x] = 255
            if x0 is None or x < x0:
                x0 = x
            if y0 is None or y < y0:
                y0 = y
            if x > x1:
                x1 = x
            if y > y1:
                y1 = y
    if count == 0:
        return 0, None, bytes(mask)
    return count, (x0, y0, x1, y1), bytes(mask)


def mask_to_rgb(mask):
    rgb = bytearray(len(mask) * 3)
    for index, value in enumerate(mask):
        if value:
            rgb[index * 3:index * 3 + 3] = b"\xff\xff\xff"
    return bytes(rgb)


def fast_pixel_count(ours, reference):
    if ours == reference:
        return 0
    difference = (int.from_bytes(ours, "big") ^ int.from_bytes(reference, "big")).to_bytes(len(ours), "big")
    translated = difference.translate(NONZERO_BYTE)
    combined = bytes(map(int.__or__, map(int.__or__, translated[0::3], translated[1::3]),
                         translated[2::3]))
    return combined.count(1)


def column_of(name):
    return COLUMNS.index(name)


def offset_hits(ours, reference, frame, index, limit):
    return [k for k in range(-limit, limit + 1)
            if k != 0 and (frame + k) in reference and reference[frame + k][index] == ours[frame][index]]


def offset_counts(ours, reference, index, limit):
    equal_at_zero = 0
    matches = Counter()
    only = Counter()
    hits_by_frame = {}
    no_match = []
    frames = sorted(frame for frame in ours if frame in reference)
    for frame in frames:
        if ours[frame][index] == reference[frame][index]:
            equal_at_zero += 1
            continue
        hits = offset_hits(ours, reference, frame, index, limit)
        hits_by_frame[frame] = hits
        for k in hits:
            matches[k] += 1
        if len(hits) == 1:
            only[hits[0]] += 1
        if not hits:
            no_match.append(frame)
    return {
        "frames": frames,
        "equal_at_zero": equal_at_zero,
        "differing": len(frames) - equal_at_zero,
        "matches": matches,
        "only": only,
        "hits_by_frame": hits_by_frame,
        "no_match": no_match,
    }


def difference_runs(ours, reference, index):
    runs = []
    start = None
    for frame in sorted(ours):
        differing = frame in reference and ours[frame][index] != reference[frame][index]
        if differing and start is None:
            start = frame
        if not differing and start is not None:
            runs.append((start, frame - start))
            start = None
    if start is not None:
        runs.append((start, max(ours) + 1 - start))
    return runs


def describe_column(name, counts, limit):
    lines = [f"{name}:", f"  equal at k=0: {counts['equal_at_zero']} of {len(counts['frames'])} frames",
             f"  differing at k=0: {counts['differing']}"]
    matched = sum(1 for hits in counts["hits_by_frame"].values() if hits)
    percentage = 100.0 * matched / counts["differing"] if counts["differing"] else 0.0
    lines.append(f"  of those, equal at some k in -{limit}..+{limit}: {matched}"
                 f" ({percentage:.1f}% of differing frames)")
    if matched:
        lines.append("    " + "  ".join(f"k={k:+d} {counts['matches'][k]}" for k in
                                        range(-limit, limit + 1) if k))
        lines.append("    matched only at " + ", ".join(
            f"k={k:+d} {counts['only'][k]}" for k in range(-limit, limit + 1) if k and counts["only"][k]))
    lines.append(f"  equal at no k in -{limit}..+{limit}: {len(counts['no_match'])}")
    if counts["no_match"]:
        first = counts["no_match"][:10]
        lines.append(f"    first frames with no match: {', '.join(str(frame) for frame in first)}")
    return lines


def run_table(ours, reference, limit):
    runs = difference_runs(ours, reference, column_of("fb"))
    by_frame = offset_counts(ours, reference, column_of("fb"), limit)["hits_by_frame"]
    lines = [f"runs of consecutive framebuffer differences: {len(runs)}",
             "  start  length  offset matches inside the run (k: frames)  frames with no k match"]
    for start, length in runs:
        inside = Counter()
        none = 0
        for frame in range(start, start + length):
            hits = by_frame.get(frame, [])
            if not hits:
                none += 1
            for k in hits:
                inside[k] += 1
        matches = " ".join(f"{k:+d}:{inside[k]}" for k in range(-limit, limit + 1) if k and inside[k])
        lines.append(f"  {start:5d}  {length:6d}  {matches or '-':42s}  {none}")
    return lines


def offsets_report(ours, reference, ours_dir, reference_dir, limit):
    header = [f"ours: {ours_dir}", f"reference: {reference_dir}",
              f"frames: {len(ours)}",
              "rule: frames equal at k=0 are counted there only; an offset match is counted"
              " only for frames that differ at k=0, so a still picture cannot inflate a lag."]
    lines = list(header)
    for name in TABLE_COLUMNS:
        lines.append("")
        lines.extend(describe_column(name, offset_counts(ours, reference, COLUMNS.index(name), limit), limit))
    lines.append("")
    lines.extend(run_table(ours, reference, limit))
    return "\n".join(lines) + "\n"


def pixel_report(ours, reference, ours_dir, reference_dir):
    runs = difference_runs(ours, reference, column_of("fb"))
    lines = [f"pixel differences on frames whose framebuffer hash differs",
             f"ours: {ours_dir}", f"reference: {reference_dir}"]
    rows = []
    for frame in sorted(ours):
        if frame not in reference or ours[frame][column_of("fb")] == reference[frame][column_of("fb")]:
            continue
        ours_pixels = load_frame(Path(ours_dir) / "frames" / f"{frame:06d}.ppm")
        reference_pixels = load_frame(Path(reference_dir) / "frames" / f"{frame:06d}.ppm")
        count = fast_pixel_count(ours_pixels, reference_pixels)
        rows.append((frame, count, FRAME_WIDTH * FRAME_HEIGHT))
    counts = sorted(row[1] for row in rows)
    total = rows[0][2] if rows else 0
    lines.append(f"frames with a differing framebuffer hash: {len(rows)}")
    if counts:
        lines.append(f"differing pixels per frame: min {counts[0]}  p25 {counts[len(counts) // 4]}"
                     f"  median {counts[len(counts) // 2]}  p75 {counts[3 * len(counts) // 4]}"
                     f"  max {counts[-1]}  (of {total} visible pixels)")
        buckets = [(1, 10), (11, 100), (101, 1000), (1001, 10000), (10001, total)]
        for low, high in buckets:
            selected = [frame for frame, count, _ in rows if low <= count <= high]
            lines.append(f"  {low:5d}..{high:5d} px: {len(selected):4d} frames"
                         + (f"  first {', '.join(str(frame) for frame in selected[:8])}" if selected else ""))
    lines.append("")
    lines.append("  run start  length  frames  median px  max px")
    for start, length in runs:
        inside = [(frame, count) for frame, count, _ in rows if start <= frame < start + length]
        if inside:
            values = sorted(count for _, count in inside)
            lines.append(f"  {start:9d}  {length:6d}  {len(inside):6d}  {values[len(values) // 2]:9d}"
                         f"  {values[-1]:6d}")
    lines.append("")
    lines.append("  frame  differing_px  columns_that_differ")
    for frame, count, _ in rows:
        differing = [name for name, index in zip(COLUMNS, range(len(COLUMNS)))
                     if ours[frame][index] != reference[frame][index]]
        lines.append(f"  {frame:6d}  {count:11d}  {','.join(differing) or '-'}")
    return "\n".join(lines) + "\n"


def choose_frames(ours, reference, required):
    runs = difference_runs(ours, reference, column_of("fb"))
    if not runs:
        return []
    candidates = set()
    for start, length in runs:
        candidates.add(start + length // 2)
        if length > 60:
            candidates.add(start + length // 4)
            candidates.add(start + 3 * length // 4)
    first = runs[0][0]
    no_match = offset_counts(ours, reference, column_of("fb"), 3)["no_match"]
    chosen = [first]
    if no_match:
        middle = no_match[len(no_match) // 2]
        if middle not in chosen:
            chosen.append(middle)
    candidates.add(first)
    while len(chosen) < required:
        remaining = sorted(frame for frame in candidates if frame not in chosen)
        if not remaining:
            break
        chosen.append(max(remaining, key=lambda frame: min(abs(frame - pick) for pick in chosen)))
    return sorted(chosen)


def frame_columns(ours, reference, frame):
    return " ".join(f"{name}={'equal' if ours[frame][index] == reference[frame][index] else 'DIFF'}"
                    for name, index in zip(COLUMNS, range(len(COLUMNS))))


def write_diff_picture(path, frame, ours_dir, reference_dir, scale):
    ours_pixels = load_frame(Path(ours_dir) / "frames" / f"{frame:06d}.ppm")
    reference_pixels = load_frame(Path(reference_dir) / "frames" / f"{frame:06d}.ppm")
    width, height = FRAME_WIDTH, FRAME_HEIGHT
    count, box, mask = diff_pixels(ours_pixels, reference_pixels, width, height)
    labels = 20
    gap = 4
    scaled_width, scaled_height, ours_scaled = scale_pixels(ours_pixels, width, height, scale)
    _, _, reference_scaled = scale_pixels(reference_pixels, width, height, scale)
    _, _, mask_scaled = scale_pixels(mask_to_rgb(mask), width, height, scale)
    canvas_height = labels + scaled_height * 3 + gap * 2
    canvas, canvas_width = new_canvas(scaled_width, canvas_height, (24, 24, 24))
    draw_text(canvas, canvas_width, 4, 3, str(frame), 2)
    blit(canvas, canvas_width, 0, labels, ours_scaled, scaled_width, scaled_height)
    blit(canvas, canvas_width, 0, labels + scaled_height + gap, reference_scaled, scaled_width, scaled_height)
    blit(canvas, canvas_width, 0, labels + 2 * (scaled_height + gap), mask_scaled, scaled_width, scaled_height)
    write_png(path, canvas_width, canvas_height, bytes(canvas))
    return count, box


def write_contact_sheet(path, caption_path, ours_dir, reference_dir, step, scale):
    ours_frames = sorted(int(item.stem) for item in (Path(ours_dir) / "frames").glob("*.ppm"))
    total = max(ours_frames) + 1
    frame_numbers = list(range(0, total, step))
    label_height = 7 * 2 + 6
    gap = 2 * scale
    between = 4 * scale
    pair_height = label_height + FRAME_HEIGHT * scale * 2 + gap
    canvas_width = FRAME_WIDTH * scale
    canvas_height = len(frame_numbers) * pair_height + max(0, len(frame_numbers) - 1) * between
    canvas, _ = new_canvas(canvas_width, canvas_height)
    caption = ["row frame y_ours y_reference"]
    for row, frame in enumerate(frame_numbers):
        ours_pixels = load_frame(Path(ours_dir) / "frames" / f"{frame:06d}.ppm")
        reference_pixels = load_frame(Path(reference_dir) / "frames" / f"{frame:06d}.ppm")
        width, height = FRAME_WIDTH, FRAME_HEIGHT
        _, _, ours_scaled = scale_pixels(ours_pixels, width, height, scale)
        _, _, reference_scaled = scale_pixels(reference_pixels, width, height, scale)
        top = row * (pair_height + between)
        draw_text(canvas, canvas_width, 4, top + 3, str(frame), 2)
        ours_y = top + label_height
        reference_y = ours_y + FRAME_HEIGHT * scale + gap
        blit(canvas, canvas_width, 0, ours_y, ours_scaled, FRAME_WIDTH * scale, FRAME_HEIGHT * scale)
        blit(canvas, canvas_width, 0, reference_y, reference_scaled, FRAME_WIDTH * scale, FRAME_HEIGHT * scale)
        caption.append(f"{row} {frame} {ours_y} {reference_y}")
    write_png(path, canvas_width, canvas_height, bytes(canvas))
    Path(caption_path).write_text("\n".join(caption) + "\n", encoding="utf-8")


def write_video(path, ours_dir, reference_dir, fps):
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("ffmpeg is not on PATH; run inside the dev shell")
    command = [
        ffmpeg, "-hide_banner", "-loglevel", "error", "-y",
        "-framerate", str(fps), "-start_number", "0",
        "-i", str(Path(ours_dir) / "frames" / "%06d.ppm"),
        "-framerate", str(fps), "-start_number", "0",
        "-i", str(Path(reference_dir) / "frames" / "%06d.ppm"),
        "-filter_complex",
        f"[0:v]pad={VIDEO_WIDTH + 2}:{VIDEO_HEIGHT}:0:0:black[left];"
        f"[1:v]pad={VIDEO_WIDTH + 2}:{VIDEO_HEIGHT}:2:0:black[right];"
        f"[left][right]hstack=inputs=2:shortest=1[v]",
        "-map", "[v]", "-r", str(fps),
        "-c:v", "libx264", "-preset", "medium", "-crf", "18", "-pix_fmt", "yuv420p",
        "-movflags", "+faststart", str(path),
    ]
    subprocess.run(command, check=True)
    return command


def picture_matches(ours, reference, ours_dir, reference_dir):
    index = {}
    for frame in sorted(reference):
        path = Path(reference_dir) / "frames" / f"{frame:06d}.ppm"
        index.setdefault(zlib.crc32(load_frame(path)), []).append(frame)
    rows = []
    for frame in sorted(ours):
        if frame not in reference or ours[frame][column_of("fb")] == reference[frame][column_of("fb")]:
            continue
        path = Path(ours_dir) / "frames" / f"{frame:06d}.ppm"
        hits = index.get(zlib.crc32(load_frame(path)), [])
        rows.append((frame, [hit - frame for hit in hits]))
    return rows


def match_report(ours, reference, ours_dir, reference_dir):
    rows = picture_matches(ours, reference, ours_dir, reference_dir)
    matched = [row for row in rows if row[1]]
    unmatched = [row for row in rows if not row[1]]
    lines = ["pixel-identical reference frames for every frame whose framebuffer hash differs",
             f"ours: {ours_dir}", f"reference: {reference_dir}"]
    lines.append(f"differing frames: {len(rows)}")
    lines.append(f"  pixel-identical to some reference frame in the movie: {len(matched)}")
    lines.append(f"  identical to no reference frame anywhere in the movie: {len(unmatched)}")
    lines.append("")
    groups = []
    for frame, offsets in rows:
        text = ",".join(f"{offset:+d}" for offset in offsets) if offsets else "-"
        if groups and groups[-1][3] == text and groups[-1][0] + groups[-1][2] == frame:
            groups[-1][2] += 1
        else:
            groups.append([frame, frame, 1, text])
    lines.append("  frames  count  offset to a pixel-identical reference frame")
    for start, _, length, text in groups:
        if len(text) > 96:
            text = text[:93] + "..."
        lines.append(f"  {start}-{start + length - 1}  {length:5d}  {text}")
    return "\n".join(lines) + "\n"


def write_diff_set(frames, out_dir, ours_dir, reference_dir, scale, ours, reference):
    lines = []
    for frame in frames:
        path = out_dir / f"diff_{frame:06d}.png"
        count, box = write_diff_picture(path, frame, ours_dir, reference_dir, scale)
        box_text = f"{box[0]},{box[1]}..{box[2]},{box[3]}" if box else "-"
        line = (f"frame {frame:5d}  differing_pixels={count:6d}  bbox={box_text:20s}"
                f"  {frame_columns(ours, reference, frame)}  {path}")
        lines.append(line)
        print(line)
    (out_dir / "diff_frames.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
    return lines


def parse_args():
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)

    def add_common(subparser):
        subparser.add_argument("--ours", type=Path, required=True, help="our run directory")
        subparser.add_argument("--reference", type=Path, required=True, help="reference run directory")
        subparser.add_argument("--out", type=Path, required=True, help="output directory")

    offsets = subparsers.add_parser("offsets", help="offset tables from the hash columns")
    add_common(offsets)
    offsets.add_argument("--limit", type=int, default=3)

    stats = subparsers.add_parser("stats", help="pixel difference counts over the whole movie")
    add_common(stats)

    matches = subparsers.add_parser("matches", help="pixel-identical reference frames anywhere in the movie")
    add_common(matches)

    diff = subparsers.add_parser("diff", help="three-panel pictures for chosen frames")
    add_common(diff)
    diff.add_argument("--frames", default="", help="comma-separated frame numbers; default: chosen")
    diff.add_argument("--count", type=int, default=8, help="frames chosen when --frames is empty")
    diff.add_argument("--scale", type=int, default=2)

    contact = subparsers.add_parser("contact", help="contact sheet, ours above reference")
    add_common(contact)
    contact.add_argument("--name", required=True, help="movie name for the output files")
    contact.add_argument("--step", type=int, default=120)
    contact.add_argument("--scale", type=int, default=2)

    video = subparsers.add_parser("video", help="side-by-side video, ours left, reference right")
    add_common(video)
    video.add_argument("--name", required=True, help="movie name for the output files")
    video.add_argument("--fps", type=int, default=60)

    everything = subparsers.add_parser("all", help="offsets, stats, diffs, contact sheet and video")
    add_common(everything)
    everything.add_argument("--root", type=Path, default=None,
                            help="directory for the contact sheet and video (default: --out)")
    everything.add_argument("--name", required=True, help="movie name for the output files")
    everything.add_argument("--step", type=int, default=120)
    everything.add_argument("--fps", type=int, default=60)
    everything.add_argument("--scale", type=int, default=2)
    everything.add_argument("--count", type=int, default=8)
    return parser.parse_args()


def main():
    args = parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    ours = load_hashes(args.ours)
    reference = load_hashes(args.reference)

    if args.command == "offsets":
        text = offsets_report(ours, reference, args.ours, args.reference, args.limit)
        (args.out / "offsets.txt").write_text(text, encoding="utf-8")
        sys.stdout.write(text)
        return 0

    if args.command == "stats":
        text = pixel_report(ours, reference, args.ours, args.reference)
        (args.out / "pixel_stats.txt").write_text(text, encoding="utf-8")
        sys.stdout.write(text)
        return 0

    if args.command == "matches":
        text = match_report(ours, reference, args.ours, args.reference)
        (args.out / "picture_matches.txt").write_text(text, encoding="utf-8")
        sys.stdout.write(text)
        return 0

    if args.command == "diff":
        if args.frames:
            frames = [int(value) for value in args.frames.split(",")]
        else:
            frames = choose_frames(ours, reference, args.count)
        write_diff_set(frames, args.out, args.ours, args.reference, args.scale, ours, reference)
        return 0

    if args.command == "contact":
        picture = args.out / f"{args.name}_contact.png"
        caption = args.out / f"{args.name}_contact.txt"
        write_contact_sheet(picture, caption, args.ours, args.reference, args.step, args.scale)
        print(f"contact sheet: {picture} ({picture.stat().st_size} bytes, "
              f"every {args.step}th frame, ours above reference)")
        print(f"captions: {caption}")
        return 0

    if args.command == "video":
        path = args.out / f"{args.name}_side_by_side.mp4"
        write_video(path, args.ours, args.reference, args.fps)
        print(f"video: {path} ({path.stat().st_size} bytes, {args.fps} frames per second, "
              f"ours left, reference right)")
        return 0

    if args.command == "all":
        root = args.root if args.root is not None else args.out
        root.mkdir(parents=True, exist_ok=True)
        text = offsets_report(ours, reference, args.ours, args.reference, 3)
        (args.out / "offsets.txt").write_text(text, encoding="utf-8")
        sys.stdout.write(text)
        text = pixel_report(ours, reference, args.ours, args.reference)
        (args.out / "pixel_stats.txt").write_text(text, encoding="utf-8")
        sys.stdout.write(text.split("\n  frame  differing_px")[0] + "\n")
        text = match_report(ours, reference, args.ours, args.reference)
        (args.out / "picture_matches.txt").write_text(text, encoding="utf-8")
        sys.stdout.write(text)
        write_diff_set(choose_frames(ours, reference, args.count), args.out,
                       args.ours, args.reference, args.scale, ours, reference)
        picture = root / f"{args.name}_contact.png"
        caption = root / f"{args.name}_contact.txt"
        write_contact_sheet(picture, caption, args.ours, args.reference, args.step, args.scale)
        print(f"contact sheet: {picture} ({picture.stat().st_size} bytes, every {args.step}th frame)")
        path = root / f"{args.name}_side_by_side.mp4"
        write_video(path, args.ours, args.reference, args.fps)
        print(f"video: {path} ({path.stat().st_size} bytes, {args.fps} frames per second)")
        return 0

    return 2


if __name__ == "__main__":
    raise SystemExit(main())
