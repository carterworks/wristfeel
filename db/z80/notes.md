# Z80 driver: addresses, names and measured facts

Addresses, sizes, checksums and names only; no bytes and no listings.  The
translator reads the image from `rom/ristar.md`; `db/z80/image.txt` pins it by
SHA-1.

## Image and loader

- ROM source `0x0CC599`, size `0x165B` (5723 bytes), SHA-1
  `fef63d6eeb80a73f8d86b6070bc461b44b10d071`.
- Loader `0x0C979A`: copies `0x2DC` bytes from `0x0CC599` to `0xA00000`, then
  `0x137F` bytes from `0x0CC875` to `0xA002DC`.  The sources are adjacent, so
  the image is one contiguous region.  The loader is `0x0C97B8`/`0x0C97BE`/
  `0x0C97C4` (source/destination/count-1) and `0x0C97CE`/`0x0C97D4`/
  `0x0C97DA`; `tests/z80/check.py` decodes those six instructions and checks
  the sums.
- Z80 RAM layout as loaded: code `0x0000-0x02DB`, data `0x02DC-0x165A`.
- Mailbox: slot A `0x1FEA-0x1FF3`, slot B `0x1FF4-0x1FFD`, kick `0x1FFE`,
  busy `0x1FFF`.  The init path clears `0x1FEA-0x1FFF` with the `ldir` at
  `0x0011`.

## Entries and interrupts

- `0x0000` reset: `di` x3, `ld sp,0x1FEA`, clear the mailbox, enable the DAC,
  wait for `0x1FFE`.
- `0x0038` work loop: RST 38 and the fall-through continuation of the init
  path at `0x0030-0x0037`.
- No `ei`, no `im` anywhere in the image; the reset default is IM 0.  The
  driver is polled, not interrupted.
- `0x0066` is not an NMI handler; it is the `jr z` inside the streaming
  routine at `0x0064`.  The image has no NMI handler.

## Size

- 360 instructions, 732 code bytes, 4991 data bytes, 0 unreached bytes in the
  code range.
- 13 calls, 8 returns, no `jp (hl)`, no `jp (ix/iy)`, no push+ret dispatcher.
- 0 `in`/`out` instructions; the PSG at `0x7F11` is never touched.
- No ED `ld (nn),rr`/`ld rr,(nn)` form.  The decoder's four-byte length for
  those eight encodings therefore does not move the walk: 360 instructions,
  732 code bytes, 13 calls, 8 returns and 0 unreached bytes are unchanged.
- Three `bit 7,(hl)` sites: `0x00A1`, `0x0131`, `0x01A4`.  Their F3/F5 come
  from the WZ/MEMPTR high byte, which the translator now models.

## Self-modifying operands

`0x0274` reads `0x1FF6` (slot A bank byte) and patches 14 `ld (hl),n` operands:
`0x0087 0x0089 0x008B 0x008D 0x008F 0x0091 0x0093` and
`0x0117 0x0119 0x011B 0x011D 0x011F 0x0121 0x0123`.

`0x02A8` reads `0x1FEC` (slot B bank byte) and patches:
`0x006E 0x0070 0x0072 0x0074 0x0076 0x0078 0x007A` and
`0x0171 0x0173 0x0175 0x0177 0x0179 0x017B 0x017D`.

`db/z80/selfmod.txt` is the authoritative list, one byte per line with the
patching routine.  The generated code reads those operands from RAM.

## Memory-mapped registers

- Bank register `0x6000`: seven groups of nine writes, one per byte of the
  9-byte bank value: `0x006D-0x007D`, `0x0086-0x0096`, `0x00FD-0x010D`,
  `0x0116-0x0126`, `0x0170-0x0180`, `0x0189-0x0199`, `0x0263-0x0272`.
  `0x0260` is the routine called with `hl = 0x6000`; the other six groups are
  inside the streaming loops.
- YM `0x4000` register select/status (bit 7 busy), `0x4001` data.
  Accesses: `0x001F` read, `0x0028` write, `0x002D` write (init); the triples
  `0x00A1/0x00A5/0x00A8`, `0x0131/0x0135/0x0138`, `0x01A4/0x01A8/0x01AB`;
  `0x01DE` read, `0x01E7` write, `0x01EB` write (the `0x2B`/DAC path).
- Mailbox: `0x01F4` reads a 10-byte record through IX (slot A at `0x1FEA`,
  slot B at `0x1FF4`); `0x022C` steps the banked window pointer at
  `(ix+7)/(ix+8)`; `0x01D9` writes the `0x2B`/DAC values and clears
  `0x1FFF`; `0x0034-0x0035` clears `0x1FFE`.
- Banked window: `0x022C` loads `bc = 0x8000`, tests `(ix+7)/(ix+8)` and steps
  the high byte by `0x80` when it underflows (one 32 KiB bank).

## Analysis report

`build/z80/analysis.txt` (build product) lists every access with its site,
direction and resolved address.  `./dev check-z80` regenerates it and fails if
an indirect transfer is unresolved and not listed in `db/z80/indirect.txt`, or
if a code byte is written that is not in `db/z80/selfmod.txt`.
