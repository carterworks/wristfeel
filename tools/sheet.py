#!/usr/bin/env python3
"""Tile PPM frames from a run directory into one PNG contact sheet."""
import argparse
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

CELL_WIDTH = 320
CELL_HEIGHT = 224


def frame_number(path):
    return int(path.stem)


def load_frame(path):
    image = Image.open(path).convert("RGB")
    cell = Image.new("RGB", (CELL_WIDTH, CELL_HEIGHT))
    cell.paste(image, (0, 0))
    return cell


def render_frame(path, scale, font):
    image = load_frame(path).resize(
        (max(1, round(CELL_WIDTH * scale)), max(1, round(CELL_HEIGHT * scale))),
        Image.NEAREST,
    )
    draw = ImageDraw.Draw(image)
    text = str(frame_number(path))
    left, top, right, bottom = draw.textbbox((0, 0), text, font=font)
    draw.rectangle((0, 0, right + 4, bottom + 2), fill="black")
    draw.text((2, 1 - top), text, fill="white", font=font)
    return image


def parse_args():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run_dir", type=Path)
    parser.add_argument("out_png", type=Path)
    parser.add_argument("--every", type=int, default=1)
    parser.add_argument("--scale", type=float, default=0.5)
    parser.add_argument("--cols", type=int, default=10)
    parser.add_argument("--from", dest="first", type=int, default=None)
    parser.add_argument("--to", dest="last", type=int, default=None)
    return parser.parse_args()


def main():
    args = parse_args()
    frames = []
    for path in sorted((args.run_dir / "frames").glob("*.ppm"), key=frame_number):
        number = frame_number(path)
        if number % args.every:
            continue
        if args.first is not None and number < args.first:
            continue
        if args.last is not None and number > args.last:
            continue
        frames.append(path)

    if not frames:
        raise SystemExit(f"no frames selected in {args.run_dir / 'frames'}")

    font = ImageFont.load_default()
    thumbnails = [render_frame(path, args.scale, font) for path in frames]
    thumb_width, thumb_height = thumbnails[0].size
    cols = min(args.cols, len(thumbnails))
    rows = (len(thumbnails) + cols - 1) // cols
    sheet = Image.new(
        "RGB", (thumb_width * cols, thumb_height * rows), "black"
    )
    for index, thumbnail in enumerate(thumbnails):
        sheet.paste(thumbnail, ((index % cols) * thumb_width, (index // cols) * thumb_height))

    args.out_png.parent.mkdir(parents=True, exist_ok=True)
    sheet.save(args.out_png)
    print(f"{len(thumbnails)} frames -> {args.out_png} ({sheet.width}x{sheet.height})")


if __name__ == "__main__":
    main()
