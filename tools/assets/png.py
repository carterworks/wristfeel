#!/usr/bin/env python3
"""Minimal PNG writer built only on the standard library.

The tiles and palette sheets are written as 8-bit RGB.  The encoder uses no
filtering (filter type 0 on every row) and a single IDAT chunk, which every
decoder accepts; it is not meant for photographs or very large images.
"""

import struct
import zlib

PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"


class PngError(Exception):
    pass


def _chunk(kind, payload):
    return (
        struct.pack(">I", len(payload))
        + kind
        + payload
        + struct.pack(">I", zlib.crc32(kind + payload) & 0xFFFFFFFF)
    )


def write_rgb(path, width, height, pixels):
    """Write an 8-bit RGB image.

    `pixels` is a flat bytes-like object of width*height*3 bytes, or a
    sequence of rows, each a flat bytes-like object of width*3 bytes.
    """
    if width <= 0 or height <= 0:
        raise PngError("image size must be positive")
    rows = []
    if isinstance(pixels, (bytes, bytearray, memoryview)):
        data = bytes(pixels)
        if len(data) != width * height * 3:
            raise PngError("pixel buffer has the wrong size")
        for y in range(height):
            rows.append(data[y * width * 3:(y + 1) * width * 3])
    else:
        for row in pixels:
            row = bytes(row)
            if len(row) != width * 3:
                raise PngError("row %d has the wrong size" % len(rows))
            rows.append(row)
        if len(rows) != height:
            raise PngError("row count does not match height")
    raw = bytearray()
    for row in rows:
        raw.append(0)
        raw.extend(row)
    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    with open(path, "wb") as handle:
        handle.write(PNG_SIGNATURE)
        handle.write(_chunk(b"IHDR", header))
        handle.write(_chunk(b"IDAT", zlib.compress(bytes(raw), 9)))
        handle.write(_chunk(b"IEND", b""))


def read_rgb(path):
    """Decode the 8-bit RGB PNGs this writer produces.

    Rejects anything else: another bit depth, a colour type other than RGB,
    interlacing, or a filter other than 0.  That is enough to prove the files
    written here are real PNGs with the expected pixels.
    """
    with open(path, "rb") as handle:
        data = handle.read()
    if not data.startswith(PNG_SIGNATURE):
        raise PngError("%s is not a PNG" % path)
    position = len(PNG_SIGNATURE)
    width = height = None
    idat = bytearray()
    while position + 8 <= len(data):
        length = struct.unpack_from(">I", data, position)[0]
        kind = data[position + 4:position + 8]
        payload = data[position + 8:position + 8 + length]
        crc = struct.unpack_from(">I", data, position + 8 + length)[0]
        if crc != (zlib.crc32(kind + payload) & 0xFFFFFFFF):
            raise PngError("%s has a bad %s checksum" % (path, kind.decode()))
        position += 12 + length
        if kind == b"IHDR":
            width, height, depth, colour, compression, filtering, interlace = (
                struct.unpack(">IIBBBBB", payload)
            )
            if depth != 8 or colour != 2 or interlace != 0:
                raise PngError("%s is not an 8-bit RGB PNG" % path)
        elif kind == b"IDAT":
            idat.extend(payload)
        elif kind == b"IEND":
            break
    if width is None or height is None:
        raise PngError("%s has no IHDR" % path)
    raw = zlib.decompress(bytes(idat))
    stride = width * 3
    if len(raw) != (stride + 1) * height:
        raise PngError("%s has the wrong data size" % path)
    rows = []
    for y in range(height):
        start = y * (stride + 1)
        if raw[start] != 0:
            raise PngError("%s uses a row filter this reader does not accept" % path)
        rows.append(raw[start + 1:start + 1 + stride])
    return width, height, rows


def main(argv):
    import argparse

    parser = argparse.ArgumentParser(description="inspect a PNG written by this module")
    parser.add_argument("path")
    args = parser.parse_args(argv)
    width, height, _ = read_rgb(args.path)
    print("%s: PNG %dx%d RGB, valid" % (args.path, width, height))
    return 0


if __name__ == "__main__":
    import sys

    sys.exit(main(sys.argv[1:]))
