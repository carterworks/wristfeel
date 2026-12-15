"""Limits: copied runs shorter than 48 bytes; data that was compressed, encrypted or re-encoded in a form other than B1-B4; data re-expressed as code."""

import base64
import binascii
import bisect
import hashlib
import re
import subprocess
from pathlib import Path

WINDOW = 24
MIN_DISTINCT = 8
MIN_LISTING_LINES = 12
MIN_OPERAND_LINES = 8
MIN_COPIED_WINDOW = 16
MIN_COPIED_MATCHES = 12
MIN_COPIED_INSNS = 6
MIN_GEN_LINE_LENGTH = 12

_MNEMONICS = set((
    "move movea moveq movem movep lea pea jsr jmp bsr bra rts rte rtr "
    "add adda addi addq addx sub suba subi subq subx cmp cmpa cmpi cmpm "
    "tst clr neg negx not and andi or ori eor eori lsl lsr asl asr rol ror "
    "roxl roxr swap ext btst bset bclr bchg mulu muls divu divs link unlk "
    "trap nop dbf dbra dbeq dbne beq bne bcc bcs bpl bmi bge blt bgt ble "
    "bhi bls bvc bvs st sf seq sne exg tas stop ld jr jp djnz call ret push "
    "pop inc dec xor cp rst ldir lddr exx di ei halt rla rra rlca rrca"
).split())

_HEX_GROUP_RE = re.compile(r"[0-9A-Fa-f]+")
_ADDRESS_RE = re.compile(r"[0-9A-Fa-f]{4,8}:?")
_MNEMONIC_RE = re.compile(r"([A-Za-z]+)(?:\.([bwls]))?")
_OPERAND_RE = re.compile(r"[#$(,%]")
_REGISTER_RE = re.compile(
    r"(?<![0-9A-Za-z_])(?:d[0-7]|a[0-7]|sp|hl|bc|de|ix|iy|af)(?![0-9A-Za-z_])",
    re.IGNORECASE,
)

_TOKEN_B1 = re.compile(
    r"(?:0[xX][0-9A-Fa-f]{2}[uUlL]*(?![0-9A-Za-z_])"
    r"|\$[0-9A-Fa-f]{2}[uUlL]*(?![0-9A-Za-z_])"
    r"|[0-9][0-9A-Fa-f][hH][uUlL]*(?![0-9A-Za-z_])"
    r"|(?<![0-9A-Za-z_$])[0-9A-Fa-f]{2}[uUlL]*(?![0-9A-Za-z_]))"
)
_GAP_B1 = re.compile(r"(?is)(?:[ \t\r\n,]|dc\.b|\.byte|db)+")
_DIRECTIVE_B1 = re.compile(
    r"(?i)(?<![0-9A-Za-z_.])(?:dc\.b|\.byte|db)(?![0-9A-Za-z_.])"
)

_TOKEN_B2 = re.compile(
    r"(?:0[xX][0-9A-Fa-f]{8}[uUlL]*(?![0-9A-Za-z_])"
    r"|0[xX][0-9A-Fa-f]{4}[uUlL]*(?![0-9A-Za-z_])"
    r"|\$[0-9A-Fa-f]{8}[uUlL]*(?![0-9A-Za-z_])"
    r"|\$[0-9A-Fa-f]{4}[uUlL]*(?![0-9A-Za-z_]))"
)
_GAP_B2 = re.compile(
    r"(?is)(?:[ \t\r\n,]|dc\.[wl]|\.word|\.long|dw|dl|db)+"
)

_TOKEN_B3 = re.compile(
    r"(?<![0-9A-Za-z_$#])"
    r"(?:25[0-5]|2[0-4][0-9]|1[0-9]{2}|[1-9]?[0-9])"
    r"(?![0-9A-Za-z_])"
)
_GAP_B3 = re.compile(r"[ \t\r\n]*,[ \t\r\n]*")

_TOKEN_B4 = re.compile(r"[A-Za-z0-9+/]{64,}={0,2}")
_TOKEN_ESC = re.compile(r"\\x([0-9A-Fa-f]{2})")
_GAP_ESC = re.compile("[ \t\r\n\"']*")
_TOKEN_HEX = re.compile(r"(?<![0-9A-Za-z_])[0-9A-Fa-f]{2,}(?![0-9A-Za-z_])")
_GAP_HEX = re.compile(r"(?:\r?\n)+")
_OFFSET_COLON_RE = re.compile(r"^[ \t]*[0-9A-Fa-f]{8}:[ \t]*")
_OFFSET_SPACE_RE = re.compile(r"^[ \t]*[0-9A-Fa-f]{8}[ \t]+")
_TWO_SPACES_RE = re.compile(r"[ \t]{2,}")
_LINE_PREFIX_RE = re.compile(
    r"^(?:[ \t]+|[+\-*#|>]|[0-9]+:|[0-9]+\t|[0-9]+ \|)"
)


def _window_offsets(length):
    for start in (0, 12):
        for off in range(start, length - WINDOW + 1, WINDOW):
            yield off


def _scan_bytes(rom, data, base_contains):
    hits = []
    for off in _window_offsets(len(data)):
        window = data[off:off + WINDOW]
        if len(set(window)) < MIN_DISTINCT:
            continue
        rom_off = rom.find(window)
        if rom_off == -1:
            continue
        if base_contains(window):
            continue
        hits.append((off, rom_off))
    hits.sort()
    return hits


def find_rom_runs(rom, data):
    return [off for off, _ in _scan_bytes(rom, data, lambda _window: False)]


def _line_numbers(text):
    newlines = [i for i, ch in enumerate(text) if ch == "\n"]
    return lambda pos: bisect.bisect_left(newlines, pos) + 1


def _build_runs(text, token_re, gap_re, convert, min_tokens):
    runs = []
    tokens = []
    prev_end = None
    line_at = _line_numbers(text)

    def finish():
        if len(tokens) < min_tokens:
            return
        data = bytearray()
        lines = []
        for value, line in tokens:
            data.extend(value)
            lines.extend([line] * len(value))
        runs.append((bytes(data), lines))

    for match in token_re.finditer(text):
        if prev_end is not None and gap_re.fullmatch(text[prev_end:match.start()]) is None:
            finish()
            tokens = []
        line = line_at(match.start())
        tokens.append((convert(match.group()), line))
        prev_end = match.end()
    finish()
    return runs


def _mask_b1_directives(text):
    chars = list(text)
    for match in _DIRECTIVE_B1.finditer(text):
        for index in range(match.start(), match.end()):
            if chars[index] != "\n":
                chars[index] = " "
    return "".join(chars)


def _convert_b1(token):
    token = token.rstrip("uUlL")
    if token[:2].lower() == "0x":
        value = int(token[2:], 16)
    elif token[0] == "$":
        value = int(token[1:], 16)
    elif token[-1].lower() == "h":
        value = int(token[:-1], 16)
    else:
        value = int(token, 16)
    return bytes([value])


def _convert_b2(token):
    token = token.rstrip("uUlL")
    digits = token[2:] if token[:2].lower() == "0x" else token[1:]
    return int(digits, 16).to_bytes(len(digits) // 2, "big")


def _convert_b3(token):
    return bytes([int(token, 10)])


def _escape_runs(text):
    runs = []
    data = bytearray()
    lines = []
    prev_end = None
    line_at = _line_numbers(text)

    def finish():
        if len(data) >= 24:
            runs.append((bytes(data), lines.copy()))

    for match in _TOKEN_ESC.finditer(text):
        if prev_end is not None and _GAP_ESC.fullmatch(text[prev_end:match.start()]) is None:
            finish()
            data = bytearray()
            lines = []
        data.append(int(match.group(1), 16))
        lines.append(line_at(match.start()))
        prev_end = match.end()
    finish()
    return runs


def _hex_runs(text):
    runs = []
    digits = []
    digit_lines = []
    prev_end = None
    line_at = _line_numbers(text)

    def finish():
        byte_count = len(digits) // 2
        if byte_count < 24:
            return
        data = bytearray()
        lines = []
        for index in range(byte_count):
            high = digits[index * 2]
            low = digits[index * 2 + 1]
            data.append(int(high + low, 16))
            lines.append(digit_lines[index * 2])
        runs.append((bytes(data), lines))

    for match in _TOKEN_HEX.finditer(text):
        if prev_end is not None and _GAP_HEX.fullmatch(text[prev_end:match.start()]) is None:
            finish()
            digits = []
            digit_lines = []
        chunk = match.group()
        start = match.start()
        for offset, char in enumerate(chunk):
            digits.append(char)
            digit_lines.append(line_at(start + offset))
        prev_end = match.end()
    finish()
    return runs


def _layout_hex_tokens(rest):
    tokens = []
    for token in rest.split():
        if (
            len(token) >= 2
            and len(token) % 2 == 0
            and _HEX_GROUP_RE.fullmatch(token) is not None
        ):
            tokens.append("0x" + token)
    return " ".join(tokens)


def _strip_hex_layout_line(content):
    match = _OFFSET_COLON_RE.match(content)
    if match is not None:
        rest = content[match.end():]
        cut = _TWO_SPACES_RE.search(rest)
        if cut is not None:
            rest = rest[:cut.start()]
        return _layout_hex_tokens(rest)
    match = _OFFSET_SPACE_RE.match(content)
    if match is not None:
        rest = content[match.end():]
        pipe = rest.find("|")
        if pipe != -1:
            rest = rest[:pipe]
        return _layout_hex_tokens(rest)
    return content


def _strip_hex_layout(text):
    output = []
    for line in text.splitlines(keepends=True):
        content = line.rstrip("\r\n")
        ending = line[len(content):]
        output.append(_strip_hex_layout_line(content) + ending)
    return "".join(output)


def _is_xxd_offset_content(content):
    match = _OFFSET_COLON_RE.match(content)
    if match is None:
        return False
    rest = content[match.end():]
    cut = _TWO_SPACES_RE.search(rest)
    if cut is not None:
        rest = rest[:cut.start()]
    tokens = rest.split()
    if not tokens:
        return False
    return all(
        len(token) >= 2
        and len(token) % 2 == 0
        and _HEX_GROUP_RE.fullmatch(token) is not None
        for token in tokens
    )


def _strip_line_prefix(content):
    while content:
        if _is_xxd_offset_content(content):
            break
        match = _LINE_PREFIX_RE.match(content)
        if match is None or match.end() == 0:
            break
        content = content[match.end():]
    return content


def _strip_line_prefixes(text):
    output = []
    for line in text.splitlines(keepends=True):
        content = line.rstrip("\r\n")
        ending = line[len(content):]
        output.append(_strip_line_prefix(content) + ending)
    return "".join(output)


def _runs_for_kind(text, kind):
    prefixed = _strip_line_prefixes(text)
    if kind == "B1":
        masked = _mask_b1_directives(_strip_hex_layout(prefixed))
        return _build_runs(masked, _TOKEN_B1, _GAP_B1, _convert_b1, 24)
    if kind == "B2":
        return _build_runs(
            _strip_hex_layout(prefixed), _TOKEN_B2, _GAP_B2, _convert_b2, 12
        )
    if kind == "B3":
        return _build_runs(prefixed, _TOKEN_B3, _GAP_B3, _convert_b3, 24)
    if kind == "ESC":
        return _escape_runs(prefixed)
    if kind == "HEX":
        return _hex_runs(prefixed)
    runs = []
    line_at = _line_numbers(text)
    for match in _TOKEN_B4.finditer(text):
        run = match.group()
        padding = "=" * (-len(run) % 4)
        try:
            data = base64.b64decode(run + padding, validate=False)
        except (binascii.Error, ValueError):
            continue
        line = line_at(match.start())
        runs.append((data, [line] * len(data)))
    return runs


def _scan_encoded(rom, text, base_text=""):
    found = {}
    for kind in ("B1", "B2", "B3", "B4", "ESC", "HEX"):
        runs = _runs_for_kind(text, kind)
        base_runs = _runs_for_kind(base_text, kind) if base_text else []
        base_blobs = [blob for blob, _lines in base_runs]
        hits = []
        for data, lines in runs:
            for off, _rom_off in _scan_bytes(
                rom, data, lambda window: any(window in blob for blob in base_blobs)
            ):
                hits.append((lines[off] if lines else 0, off))
        if hits:
            found[kind] = (len(hits), min(line for line, _off in hits))
    return found


def _is_hex_group(token):
    return len(token) >= 2 and len(token) % 2 == 0 and _HEX_GROUP_RE.fullmatch(token) is not None


def _disassembly_line(line):
    cleaned = line.split(";", 1)[0].strip()
    if not cleaned:
        return False, False
    tokens = cleaned.split()
    index = 0
    prefix = False
    if _ADDRESS_RE.fullmatch(tokens[0]):
        prefix = True
        index = 1
    while index < len(tokens) and _is_hex_group(tokens[index]):
        prefix = True
        index += 1
    if index >= len(tokens):
        return False, False
    match = _MNEMONIC_RE.fullmatch(tokens[index])
    if match is None or match.group(1).lower() not in _MNEMONICS:
        return False, False
    has_operands = (
        prefix
        or _OPERAND_RE.search(cleaned) is not None
        or _REGISTER_RE.search(cleaned) is not None
    )
    return True, has_operands


def _looks_like_disassembly(line):
    return _disassembly_line(line)[0]


def _listing_runs(added_lines):
    runs = []
    run_start = 0
    strengths = []

    def finish():
        if len(strengths) < MIN_LISTING_LINES:
            return
        for start in range(len(strengths) - MIN_LISTING_LINES + 1):
            window = strengths[start:start + MIN_LISTING_LINES]
            if sum(1 for has_operands in window if has_operands) >= MIN_OPERAND_LINES:
                runs.append((run_start, len(strengths)))
                return

    for index, line in enumerate(added_lines):
        stripped = line.strip()
        if stripped == "" or (stripped.endswith(":") and len(stripped.split()) == 1):
            continue
        if stripped.startswith((";", "*", "//", "#")):
            continue
        is_listing, has_operands = _disassembly_line(line)
        if not is_listing:
            finish()
            strengths = []
            continue
        if not strengths:
            run_start = index
        strengths.append(has_operands)
    finish()
    return runs


def find_listing_runs(added_lines):
    return [start for start, _count in _listing_runs(added_lines)]


def _git_show_bytes(repo, commit, path):
    result = subprocess.run(
        ["git", "-C", str(repo), "show", f"{commit}:{path}"],
        capture_output=True,
    )
    if result.returncode != 0:
        return None
    return result.stdout


def _changed_paths(context):
    output = context.git(
        "diff", "--name-status", "-z", "--no-renames", context.base, context.tip
    )
    parts = output.split("\0")
    paths = []
    index = 0
    while index + 1 < len(parts):
        status = parts[index][:1]
        path = parts[index + 1]
        index += 2
        if status and status != "D":
            paths.append(path)
    return paths


def _base_rom_sha1(context):
    raw = _git_show_bytes(context.repo, context.base, "rom/SHA1SUMS")
    if raw is None:
        return None
    try:
        text = raw.decode("utf-8")
    except UnicodeDecodeError:
        return None
    for line in text.splitlines():
        fields = line.strip().split(None, 1)
        if len(fields) != 2:
            continue
        digest, name = fields
        if len(digest) != 40 or any(
            ch not in "0123456789abcdefABCDEF" for ch in digest
        ):
            continue
        if name.startswith("*"):
            name = name[1:]
        if name == "ristar.md":
            return digest.lower()
    return None


def _normalise_line(line):
    return " ".join(line.split())


def _gen_line_set(repo):
    gen_dir = Path(repo) / "build" / "gen"
    files = sorted(gen_dir.glob("gen_*.c")) if gen_dir.is_dir() else []
    if not files:
        return None
    lines = set()
    for path in files:
        try:
            text = path.read_text(encoding="utf-8", errors="ignore")
        except OSError:
            continue
        for line in text.splitlines():
            normalised = _normalise_line(line)
            if len(normalised) >= MIN_GEN_LINE_LENGTH:
                lines.add(normalised)
    return lines


def _copied_translated_ranges(gen_lines, text):
    entries = []
    for number, line in enumerate(text.splitlines(), start=1):
        if not line.strip():
            continue
        normalised = _normalise_line(line)
        entries.append((number, normalised, "INSN(0x" in normalised))
    ranges = []
    for index in range(len(entries) - MIN_COPIED_WINDOW + 1):
        window = entries[index:index + MIN_COPIED_WINDOW]
        matched = [entry for entry in window if entry[1] in gen_lines]
        if len(matched) < MIN_COPIED_MATCHES:
            continue
        if sum(1 for _n, _t, has_insn in matched if has_insn) < MIN_COPIED_INSNS:
            continue
        start_line = window[0][0]
        end_line = window[-1][0]
        if ranges and start_line <= ranges[-1][1]:
            ranges[-1] = (ranges[-1][0], max(ranges[-1][1], end_line))
        else:
            ranges.append((start_line, end_line))
    return ranges


def rules(context):
    expected = _base_rom_sha1(context)
    if expected is None:
        return [("G5", ["rom/SHA1SUMS missing at base"])]
    rom_path = Path(context.repo) / "rom" / "ristar.md"
    try:
        rom = rom_path.read_bytes()
    except OSError:
        return [("G5", ["rom/ristar.md is not the expected ROM"])]
    if hashlib.sha1(rom).hexdigest() != expected:
        return [("G5", ["rom/ristar.md is not the expected ROM"])]
    gen_lines = _gen_line_set(context.repo)
    if gen_lines is None:
        return [(
            "G5",
            ["build/gen is missing: cannot scan for copied translated code"],
        )]

    failures = []
    for path in _changed_paths(context):
        tip_content = _git_show_bytes(context.repo, context.tip, path)
        if tip_content is None:
            failures.append(f"cannot read {path}")
            continue
        base_content = _git_show_bytes(context.repo, context.base, path) or b""

        raw_hits = _scan_bytes(
            rom, tip_content, lambda window: window in base_content
        )
        if raw_hits:
            first_offset, first_rom_offset = raw_hits[0]
            failures.append(
                f"{path}: {len(raw_hits)} windows of 24 bytes equal ROM bytes, "
                f"first at file offset {first_offset}, ROM offset {first_rom_offset}"
            )

        tip_text = tip_content.decode("utf-8", errors="ignore")
        base_text = base_content.decode("utf-8", errors="ignore")
        for kind, (count, first_line) in _scan_encoded(rom, tip_text, base_text).items():
            failures.append(
                f"{path}: {kind} encodes {count} windows equal to ROM bytes, "
                f"first near line {first_line}"
            )

        diff_text = context.git("diff", "-U0", context.base, context.tip, "--", path)
        added = [
            line[1:]
            for line in diff_text.splitlines()
            if line.startswith("+") and not line.startswith("+++")
        ]
        for start, count in _listing_runs(added):
            failures.append(
                f"{path}: {count} consecutive added lines look like a disassembly "
                f"listing, starting at added line {start}"
            )
        for start_line, end_line in _copied_translated_ranges(gen_lines, tip_text):
            failures.append(
                f"copied translated code: {path} lines {start_line}-{end_line}"
            )

    return [("G5", failures)]


def _run_scan(argv):
    import argparse
    import sys
    import time

    parser = argparse.ArgumentParser(prog="rom_data.py")
    subparsers = parser.add_subparsers(dest="command", required=True)
    scan = subparsers.add_parser("scan")
    scan.add_argument("--repo", required=True)
    scan.add_argument("--base", required=True)
    scan.add_argument("--tip", required=True)
    args = parser.parse_args(argv)

    class ScanContext:
        def __init__(self, repo, base, tip):
            self.repo = repo
            self.base = base
            self.tip = tip
            self.manifest = None

        def git(self, *git_args):
            proc = subprocess.run(
                ["git", "-C", str(self.repo), *git_args],
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
            )
            if proc.returncode != 0:
                detail = (proc.stderr or proc.stdout).strip()
                raise RuntimeError(f"git {' '.join(git_args)}: {detail}")
            return proc.stdout

    context = ScanContext(args.repo, args.base, args.tip)
    start = time.monotonic()
    try:
        files = len(_changed_paths(context))
        failures = []
        for rule_id, rule_failures in rules(context):
            for detail in rule_failures:
                failures.append((rule_id, detail))
        elapsed = time.monotonic() - start
    except Exception as exc:
        print(f"FAIL: g5-scan error {exc}")
        return 1
    for rule_id, detail in failures:
        print(f"g5-scan: {rule_id} {detail}")
    status = "PASS" if not failures else "FAIL"
    print(
        f"{status}: g5-scan files={files} findings={len(failures)} "
        f"seconds={elapsed:.1f}"
    )
    if failures:
        return 1
    return 0


if __name__ == "__main__":
    import sys

    raise SystemExit(_run_scan(sys.argv[1:]))
