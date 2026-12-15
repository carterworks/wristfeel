import base64
import hashlib
import json
import os
import random
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from tools.landing_rules.rom_data import _scan_encoded, find_listing_runs, find_rom_runs, rules

WORK = ROOT / "build" / "work" / "landing-gate-rom-selftest"
FAKE_ROM = random.Random(20261214).randbytes(65536)

INVENTED_GEN_LINES = []
for _i in range(20):
    _address = 0x007A0000 + _i * 4
    INVENTED_GEN_LINES.append(
        f"    L_{_address:06X}: INSN(0x{_address:08X}, {28 + 14 * (_i % 5)}) {{"
    )
    if _i % 4 == 0:
        INVENTED_GEN_LINES.append(
            f"        uint32_t value{_i} = rd32(0x{0x007B0000 + _i * 8:08X}u);"
        )
    elif _i % 4 == 1:
        INVENTED_GEN_LINES.append(
            f"        c->pending += ((c->z) ? 0 : -{2 + (_i % 3)}) * 7;"
        )
    elif _i % 4 == 2:
        INVENTED_GEN_LINES.append(
            f"        c->d[{_i % 8}] = (uint32_t)(int32_t)(int16_t)rd16(0x{0x007C0000 + _i * 16:08X}u);"
        )
    else:
        INVENTED_GEN_LINES.append(
            f"        if (!c->z) goto L_{0x007A0000 + ((_i + 3) % 20) * 4:06X};"
        )

REALISTIC_GEN_LINES = []
for _i in range(5):
    for _j in range(8):
        _line_index = _i * 8 + _j
        _address = 0x007D0000 + _line_index * 4
        if _j == 0:
            REALISTIC_GEN_LINES.append(
                f"    L_{_address:06X}: INSN(0x{_address:08X}, {28 + (_line_index % 5)}) {{"
            )
        elif _j == 1:
            REALISTIC_GEN_LINES.append(
                f"        uint32_t value{_line_index} = rd32(0x{0x007E0000 + _line_index * 4:08X}u);"
            )
        elif _j == 2:
            REALISTIC_GEN_LINES.append(
                f"        c->d[{_line_index % 8}] = (uint32_t)(value{_line_index} + {_line_index}u);"
            )
        elif _j == 3:
            REALISTIC_GEN_LINES.append(
                f"        c->n = (uint8_t)(((uint32_t)(value{_line_index}) >> 31) & 1);"
            )
        elif _j == 4:
            REALISTIC_GEN_LINES.append(
                f"        c->z = (uint8_t)((((uint32_t)(value{_line_index}) & 0xFFFFFFFFu) == 0));"
            )
        elif _j == 5:
            REALISTIC_GEN_LINES.append(
                f"        if (!c->z) goto L_{0x007D0000 + ((_line_index + 8) % 40) * 4:06X};"
            )
        elif _j == 6:
            REALISTIC_GEN_LINES.append(
                f"        c->pending += ((c->z) ? 0 : -{2 + (_line_index % 3)}) * 7;"
            )
        else:
            REALISTIC_GEN_LINES.append(
                f"        wr32((c->a[1] + 0x{0x007F0000 + _line_index * 4:06X}u), value{_line_index});"
            )

NON_GEN_LINES = []
for _i in range(10):
    _address = 0x006B0000 + _i * 4
    NON_GEN_LINES.append(
        f"    L_{_address:06X}: INSN(0x{_address:08X}, {30 + _i}) {{"
    )
    NON_GEN_LINES.append(
        f"        uint32_t other{_i} = rd16(0x{0x006D0000 + _i * 4:08X}u);"
    )


class Context:
    def __init__(self, repo, base, tip):
        self.repo = repo
        self.base = base
        self.tip = tip
        self.manifest = None

    def git(self, *args):
        return subprocess.run(
            ["git", "-C", str(self.repo), *args],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            check=True,
        ).stdout


def git(repo, *args):
    return subprocess.run(
        ["git", "-C", str(repo), *args],
        capture_output=True,
        text=True,
        check=True,
    ).stdout


GEN_FILLER_LINES = [
    f"        uint32_t pad{_index} = rd16(0x{0x00800000 + _index * 4:08X}u);"
    for _index in range(10200)
]


def new_context_repo(
    name,
    with_rom=True,
    base_files=None,
    rom_bytes=None,
    with_sha1sums=True,
    sha1sums_text=None,
    with_gen=True,
    gen_text=None,
):
    repo = WORK / name
    repo.mkdir(parents=True)
    git(repo, "init", "-q")
    git(repo, "config", "user.name", "selftest")
    git(repo, "config", "user.email", "selftest@example.invalid")
    git(repo, "config", "commit.gpgsign", "false")
    (repo / ".gitignore").write_text(
        "/rom/*\n!/rom/SHA1SUMS\n/build/\n", encoding="utf-8"
    )
    if with_rom:
        (repo / "rom").mkdir(exist_ok=True)
        (repo / "rom" / "ristar.md").write_bytes(
            FAKE_ROM if rom_bytes is None else rom_bytes
        )
    if with_sha1sums:
        (repo / "rom").mkdir(exist_ok=True)
        if sha1sums_text is None:
            digest = hashlib.sha1(FAKE_ROM).hexdigest()
            sha1sums_text = f"{digest}  ristar.md\n"
        (repo / "rom" / "SHA1SUMS").write_text(sha1sums_text, encoding="utf-8")
    if with_gen:
        gen_dir = repo / "build" / "gen"
        gen_dir.mkdir(parents=True)
        base_lines = (
            list(INVENTED_GEN_LINES)
            if gen_text is None
            else gen_text.splitlines()
        )
        needed = max(0, 10100 - len(base_lines))
        contents = "\n".join(base_lines + GEN_FILLER_LINES[:needed]) + "\n"
        (gen_dir / "gen_000.c").write_text(contents, encoding="utf-8")
        (gen_dir / "functions.json").write_text(
            '{"functions": []}\n', encoding="utf-8"
        )
    for rel, content in (base_files or {}).items():
        target = repo / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        if isinstance(content, bytes):
            target.write_bytes(content)
        else:
            target.write_text(content, encoding="utf-8")
    base = commit_all(repo, "base")
    return repo, base


def commit_all(repo, message):
    git(repo, "add", "-A")
    git(repo, "commit", "-q", "-m", message)
    return git(repo, "rev-parse", "HEAD").strip()


def c_hex_array(data):
    tokens = [f"0x{b:02X}" for b in data]
    lines = [
        "    " + ", ".join(tokens[i:i + 12]) + ","
        for i in range(0, len(tokens), 12)
    ]
    return "static const unsigned char blob[] = {\n" + "\n".join(lines) + "\n};\n"


def case_01():
    data = random.Random(20261215).randbytes(2000)
    hits = find_rom_runs(FAKE_ROM, data)
    assert hits == [], f"expected no hit, got {hits!r}"


def case_02():
    rng = random.Random(20261215)
    data = rng.randbytes(37) + FAKE_ROM[5000:5100] + rng.randbytes(1000 - 137)
    hits = find_rom_runs(FAKE_ROM, data)
    assert hits, "expected a hit"


def case_03():
    rng = random.Random(20261216)
    data = rng.randbytes(13) + FAKE_ROM[6000:6040] + rng.randbytes(100)
    hits = find_rom_runs(FAKE_ROM, data)
    return "hit" if hits else "miss"


def case_04():
    data = FAKE_ROM[5000:5100]
    text = c_hex_array(data)
    found = _scan_encoded(FAKE_ROM, text)
    assert "B1" in found, f"expected B1, got {found!r}"


def case_05():
    data = FAKE_ROM[5000:5100]
    lines = [
        "    dc.b " + ",".join(f"${b:02X}" for b in data[i:i + 12])
        for i in range(0, len(data), 12)
    ]
    found = _scan_encoded(FAKE_ROM, "\n".join(lines) + "\n")
    assert "B1" in found, f"expected B1, got {found!r}"


def case_06():
    data = FAKE_ROM[5000:5100]
    words = [
        f"0x{(data[i] << 8) | data[i + 1]:04X}"
        for i in range(0, len(data), 2)
    ]
    lines = [
        ", ".join(words[i:i + 8]) + ","
        for i in range(0, len(words), 8)
    ]
    found = _scan_encoded(FAKE_ROM, "\n".join(lines) + "\n")
    assert "B2" in found, f"expected B2, got {found!r}"


def case_07():
    data = FAKE_ROM[5000:5100]
    tokens = [str(b) for b in data]
    lines = [
        ", ".join(tokens[i:i + 12]) + ","
        for i in range(0, len(tokens), 12)
    ]
    found = _scan_encoded(FAKE_ROM, "\n".join(lines) + "\n")
    assert "B3" in found, f"expected B3, got {found!r}"


def case_08():
    data = FAKE_ROM[5000:5100]
    encoded = base64.b64encode(data).decode("ascii")
    wrapped = "\n".join(encoded[i:i + 76] for i in range(0, len(encoded), 76))
    found = _scan_encoded(FAKE_ROM, wrapped + "\n")
    assert "B4" in found, f"expected B4, got {found!r}"


def case_09():
    rom = bytearray(FAKE_ROM)
    rom[10000:10000 + 4096] = b"\x00" * 4096
    rng = random.Random(987654321)
    data = rng.randbytes(24) + b"\x00" * 200 + rng.randbytes(24)
    hits = find_rom_runs(bytes(rom), data)
    assert hits == [], f"expected no hit, got {hits!r}"


def case_10():
    disasm = [
        "00001234: 4E75   rts",
        "  move.w d0,(a1)+",
        "  lea ($FF8000).l,a0",
    ]
    fifteen = [disasm[i % len(disasm)] for i in range(15)]
    assert find_listing_runs(fifteen) == [0], f"expected one run, got {find_listing_runs(fifteen)!r}"
    eight = [disasm[i % len(disasm)] for i in range(8)]
    assert find_listing_runs(eight) == [], f"expected no run, got {find_listing_runs(eight)!r}"
    english = [
        "add the two values together",
        "or leave the room quietly",
        "and then we go home",
        "not every rule needs a reason",
        "call your friend tomorrow",
    ]
    prose = [english[i % len(english)] for i in range(15)]
    assert find_listing_runs(prose) == [], f"expected no run, got {find_listing_runs(prose)!r}"


def case_11():
    repo, base = new_context_repo("case11")
    (repo / "notes.md").write_text(
        "This is ordinary prose about the project.\n"
        "It contains no game data at all.\n",
        encoding="utf-8",
    )
    tip = commit_all(repo, "tip")
    result = rules(Context(repo, base, tip))
    assert result == [("G5", [])], f"expected [('G5', [])], got {result!r}"


def case_12():
    repo, base = new_context_repo("case12")
    (repo / "blob.bin").write_bytes(FAKE_ROM[10000:10300])
    tip = commit_all(repo, "tip")
    result = rules(Context(repo, base, tip))
    failures = result[0][1]
    assert len(failures) == 1 and "blob.bin" in failures[0], (
        f"expected one failure naming blob.bin, got {result!r}"
    )


def case_13():
    repo, base = new_context_repo("case13")
    (repo / "blob.c").write_text(c_hex_array(FAKE_ROM[12000:12100]), encoding="utf-8")
    tip = commit_all(repo, "tip")
    result = rules(Context(repo, base, tip))
    failures = result[0][1]
    assert len(failures) == 1 and "blob.c" in failures[0] and "B1" in failures[0], (
        f"expected one B1 failure naming blob.c, got {result!r}"
    )


def case_14():
    original = "/* version one */\n" + c_hex_array(FAKE_ROM[12000:12100])
    repo, base = new_context_repo("case14", base_files={"blob.c": original})
    (repo / "blob.c").write_text(
        original.replace("version one", "version two"), encoding="utf-8"
    )
    tip = commit_all(repo, "tip")
    result = rules(Context(repo, base, tip))
    assert result == [("G5", [])], f"expected [('G5', [])], got {result!r}"


def case_15():
    repo, base = new_context_repo("case15")
    disasm = [
        "00001234: 4E75   rts",
        "  move.w d0,(a1)+",
        "  lea ($FF8000).l,a0",
    ]
    text = "\n".join(disasm[i % len(disasm)] for i in range(20)) + "\n"
    (repo / "notes.md").write_text(text, encoding="utf-8")
    tip = commit_all(repo, "tip")
    result = rules(Context(repo, base, tip))
    failures = result[0][1]
    assert len(failures) == 1 and "listing" in failures[0], (
        f"expected one listing failure, got {result!r}"
    )


def case_16():
    repo, base = new_context_repo("case16", with_rom=False)
    (repo / "readme.txt").write_text("plain text\n", encoding="utf-8")
    tip = commit_all(repo, "tip")
    result = rules(Context(repo, base, tip))
    failures = result[0][1]
    assert len(failures) == 1 and "rom/ristar.md is not the expected ROM" in failures[0], (
        f"expected one bad-ROM failure, got {result!r}"
    )


def case_17():
    repo, base = new_context_repo("case17", base_files={"old.txt": "old prose\n"})
    (repo / "old.txt").unlink()
    tip = commit_all(repo, "tip")
    result = rules(Context(repo, base, tip))
    assert result == [("G5", [])], f"expected [('G5', [])], got {result!r}"


_RULES_CHILD = """
import json, subprocess, sys, time
sys.path.insert(0, sys.argv[1])
from tools.landing_rules import rom_data

class Context:
    def __init__(self, repo, base, tip):
        self.repo = repo
        self.base = base
        self.tip = tip
        self.manifest = None
    def git(self, *args):
        return subprocess.run(
            ["git", "-C", self.repo, *args],
            capture_output=True, text=True, check=True,
        ).stdout

repo, base, tip = sys.argv[2:5]
start = time.monotonic()
result = rom_data.rules(Context(repo, base, tip))
elapsed = time.monotonic() - start
print(json.dumps({"elapsed": elapsed, "result": result}))
"""


def rules_in_child_within(repo, base, tip, limit):
    try:
        proc = subprocess.run(
            [sys.executable, "-c", _RULES_CHILD, str(ROOT), str(repo), base, tip],
            capture_output=True,
            text=True,
            timeout=10,
        )
    except subprocess.TimeoutExpired:
        raise AssertionError("rules() did not finish within 10s (expected under 2s)")
    if proc.returncode != 0:
        raise AssertionError(f"rules() child failed: {proc.stderr.strip()}")
    payload = json.loads(proc.stdout.strip().splitlines()[-1])
    elapsed = payload["elapsed"]
    if elapsed >= limit:
        raise AssertionError(
            f"rules() took {elapsed:.2f}s, expected under {limit:g}s"
        )
    return [(rule_id, list(failures)) for rule_id, failures in payload["result"]]


def case_18():
    repo, base = new_context_repo("case18")
    gap = " " * 64
    (repo / "gap.txt").write_text(
        f"0x12{gap}q 0x34\n0x1234,{gap}q, 0x5678\n",
        encoding="utf-8",
    )
    tip = commit_all(repo, "tip")
    rules_in_child_within(repo, base, tip, 2.0)


def case_19():
    repo, base = new_context_repo("case19")
    lines = []
    for i in range(100):
        lines.append(f"Prose line {i} about the project{' ' * 90}and its notes.")
        lines.append(f"value_{i} = compute({i}){' ' * 80}# note")
    (repo / "notes.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
    tip = commit_all(repo, "tip")
    result = rules_in_child_within(repo, base, tip, 2.0)
    assert result == [("G5", [])], f"expected [('G5', [])], got {result!r}"


def _check_quoted_fixture(name, filename):
    repo, base = new_context_repo(name)
    (repo / filename).write_bytes(FAKE_ROM[10000:10048])
    tip = commit_all(repo, "tip")
    result = rules(Context(repo, base, tip))
    failures = result[0][1]
    assert len(failures) == 1 and filename in failures[0], (
        f"expected one failure naming {filename!r}, got {result!r}"
    )


def case_20():
    _check_quoted_fixture("case20", "fixture.bin")


def case_21():
    _check_quoted_fixture("case21", "fixture-é.bin")


def case_22():
    _check_quoted_fixture("case22", "fix\ture.bin")


def case_23():
    repo, base = new_context_repo(
        "case23", rom_bytes=b"\x00" * 4096,
    )
    (repo / "readme.txt").write_text("plain text\n", encoding="utf-8")
    tip = commit_all(repo, "tip")
    result = rules(Context(repo, base, tip))
    failures = result[0][1]
    assert len(failures) == 1 and "rom/ristar.md is not the expected ROM" in failures[0], (
        f"expected one bad-ROM failure, got {result!r}"
    )


def case_24():
    repo, base = new_context_repo("case24", with_sha1sums=False)
    (repo / "readme.txt").write_text("plain text\n", encoding="utf-8")
    tip = commit_all(repo, "tip")
    result = rules(Context(repo, base, tip))
    failures = result[0][1]
    assert len(failures) == 1 and "rom/SHA1SUMS missing at base" in failures[0], (
        f"expected one missing-SHA1SUMS failure, got {result!r}"
    )


INVENTED_OPERAND_LINES = [
    "  move.w d3,(a2)+",
    "  add.l d1,d4",
    "  cmp.b #$1A,d0",
    "  lea table_1(a5),a0",
    "  moveq #$0F,d6",
    "  subi.w #$0040,d2",
    "  eori.l #$12345678,d7",
    "  and.w (a3),d5",
    "  or.b d0,d1",
    "  tst.w d2",
    "  jsr (sub_2000).l",
    "  clr.l d0",
    "  swap d1",
    "  bclr #$03,d4",
    "  move.b d5,(a4)+",
]


def _operand_lines(count):
    return [
        INVENTED_OPERAND_LINES[i % len(INVENTED_OPERAND_LINES)]
        for i in range(count)
    ]


def case_25():
    lines = _operand_lines(10) + ["  rts", "  bra.s target_1"]
    assert len(lines) == 12
    assert find_listing_runs(lines) == [0], (
        f"expected one run, got {find_listing_runs(lines)!r}"
    )


def case_26():
    lines = _operand_lines(11) + ["  ; section break"] + _operand_lines(11)
    assert find_listing_runs(lines) == [0], (
        f"expected one run, got {find_listing_runs(lines)!r}"
    )


def case_27():
    comments = ["  ; note", "  * note", "  // note", "  # note"]
    lines = []
    listing_index = 0
    for i in range(16):
        if i % 4 == 3:
            lines.append(comments[(i // 4) % len(comments)])
        else:
            lines.append(INVENTED_OPERAND_LINES[listing_index % len(INVENTED_OPERAND_LINES)])
            listing_index += 1
    assert find_listing_runs(lines) == [0], (
        f"expected one run, got {find_listing_runs(lines)!r}"
    )


def case_28():
    lines = [
        INVENTED_OPERAND_LINES[i] + f" ; note {i}"
        for i in range(10)
    ] + ["  rts ; return", "  bra.s target_1 ; loop"]
    assert find_listing_runs(lines) == [0], (
        f"expected one run, got {find_listing_runs(lines)!r}"
    )


def case_29():
    phrases = [
        "move the old value to the table",
        "add the new value to the total",
        "and keep the result for later",
        "or choose another path",
        "not every line is code",
        "swap the two entries now",
        "clear the board before starting",
    ]
    lines = [phrases[i % len(phrases)] for i in range(30)]
    assert find_listing_runs(lines) == [], (
        f"expected no run, got {find_listing_runs(lines)!r}"
    )


def case_30():
    lines = [
        "def summarize(rows, threshold):",
        "    total = 0",
        "    count = 0",
        "    offset = 0",
    ]
    for i in range(30):
        lines.append(f"    score_{i} = rows[{i}] * threshold + offset")
    lines += [
        "    total = total + sum(rows)",
        "    count = len(rows)",
        "    offset = total - count",
        "    result = (total, count, offset)",
        "    return result",
        "",
    ]
    assert len(lines) == 40
    assert find_listing_runs(lines) == [], (
        f"expected no run, got {find_listing_runs(lines)!r}"
    )


def case_31():
    lines = [
        "- move the table into place",
        "- add the new entry",
        "- keep the old value",
        "- check the result twice",
        "- note the changed file",
        "- review the second row",
        "- test the small fixture",
        "- list the remaining items",
        "- mark the finished step",
        "- open the summary notes",
        "- close the stale branch",
        "- write the final line",
        "- read the earlier section",
        "- sort the pending names",
        "- wait for the next check",
    ]
    assert len(lines) == 15
    assert find_listing_runs(lines) == [], (
        f"expected no run, got {find_listing_runs(lines)!r}"
    )


def case_32():
    rng = random.Random(20261217)
    data = rng.randbytes(1) + FAKE_ROM[1:36] + rng.randbytes(100)
    hits = find_rom_runs(FAKE_ROM, data)
    assert hits, "expected a hit for 35 bytes at offset 1"


def case_33():
    rng = random.Random(20261218)
    data = rng.randbytes(1) + FAKE_ROM[1:35] + rng.randbytes(100)
    hits = find_rom_runs(FAKE_ROM, data)
    assert hits == [], f"expected no hit (documented miss), got {hits!r}"


def case_34():
    data = FAKE_ROM[14000:14048]
    tokens = [f"0x{b:02X}U" for b in data]
    lines = [
        "    " + ", ".join(tokens[i:i + 12]) + ","
        for i in range(0, len(tokens), 12)
    ]
    text = "static const unsigned char blob[] = {\n" + "\n".join(lines) + "\n};\n"
    found = _scan_encoded(FAKE_ROM, text)
    assert "B1" in found, f"expected B1, got {found!r}"


def case_35():
    data = FAKE_ROM[14064:14112]
    words = [
        f"0x{(data[i] << 8) | data[i + 1]:04x}u"
        for i in range(0, len(data), 2)
    ]
    lines = [
        "    " + ", ".join(words[i:i + 8]) + ","
        for i in range(0, len(words), 8)
    ]
    text = "static const unsigned short words[] = {\n" + "\n".join(lines) + "\n};\n"
    found = _scan_encoded(FAKE_ROM, text)
    assert "B2" in found, f"expected B2, got {found!r}"


def case_36():
    data = FAKE_ROM[15000:15048]
    escaped = "".join(f"\\x{b:02X}" for b in data)
    text = f'static const char blob[] = "{escaped}";\n'
    found = _scan_encoded(FAKE_ROM, text)
    assert "ESC" in found, f"expected ESC, got {found!r}"


def case_37():
    data = FAKE_ROM[15064:15112]
    lines = ["static const char blob[] ="]
    parts = [data[i:i + 16] for i in range(0, len(data), 16)]
    for index, part in enumerate(parts):
        escaped = "".join(f"\\x{b:02X}" for b in part)
        line = f'    "{escaped}"'
        if index == len(parts) - 1:
            line += ";"
        lines.append(line)
    found = _scan_encoded(FAKE_ROM, "\n".join(lines) + "\n")
    assert "ESC" in found, f"expected ESC, got {found!r}"


def case_38():
    data = FAKE_ROM[16000:16048]
    text = f'raw = bytes.fromhex("{data.hex()}")\n'
    found = _scan_encoded(FAKE_ROM, text)
    assert "HEX" in found, f"expected HEX, got {found!r}"


def case_39():
    data = FAKE_ROM[16064:16112]
    digits = data.hex()
    lines = [digits[i:i + 60] for i in range(0, len(digits), 60)]
    found = _scan_encoded(FAKE_ROM, "\n".join(lines) + "\n")
    assert "HEX" in found, f"expected HEX, got {found!r}"


def case_40():
    digest = hashlib.sha256(b"invented fixture content").hexdigest()
    found = _scan_encoded(FAKE_ROM, f'blob = "{digest}"\n')
    assert found == {}, f"expected no finding, got {found!r}"


def case_41():
    digest = hashlib.sha1(b"invented fixture content").hexdigest()
    found = _scan_encoded(FAKE_ROM, f'blob = "{digest}"\n')
    assert found == {}, f"expected no finding, got {found!r}"


def case_42():
    found = _scan_encoded(FAKE_ROM, "blob = \"" + "0" * 80 + "\"\n")
    assert found == {}, f"expected no finding, got {found!r}"


def case_43():
    commit_id = "1234567890abcdef1234567890abcdef12345678"
    found = _scan_encoded(FAKE_ROM, f"commit {commit_id}\n")
    assert found == {}, f"expected no finding, got {found!r}"


def _hexdump_c(data):
    lines = []
    for offset in range(0, len(data), 16):
        chunk = data[offset:offset + 16]
        left = " ".join(f"{b:02x}" for b in chunk[:8])
        right = " ".join(f"{b:02x}" for b in chunk[8:])
        hexpart = left + ("  " + right if right else "")
        ascii_part = "".join(chr(b) if 32 <= b < 127 else "." for b in chunk)
        lines.append(f"{offset:08x}  {hexpart:<48}  |{ascii_part}|")
    return "\n".join(lines) + "\n"


def _xxd_layout(data):
    lines = []
    for offset in range(0, len(data), 16):
        chunk = data[offset:offset + 16]
        words = [chunk[i:i + 2].hex() for i in range(0, len(chunk), 2)]
        ascii_part = "".join(chr(b) if 32 <= b < 127 else "." for b in chunk)
        lines.append(f"{offset:08x}: {' '.join(words)}  {ascii_part}")
    return "\n".join(lines) + "\n"


def case_44():
    data = FAKE_ROM[17000:17048]
    found = _scan_encoded(FAKE_ROM, _hexdump_c(data))
    assert "B1" in found, f"expected B1, got {found!r}"


def case_45():
    data = FAKE_ROM[17064:17112]
    found = _scan_encoded(FAKE_ROM, _xxd_layout(data))
    assert "B2" in found, f"expected B2, got {found!r}"


def case_46():
    data = random.Random(20261219).randbytes(48)
    for text in (_hexdump_c(data), _xxd_layout(data)):
        found = _scan_encoded(FAKE_ROM, text)
        assert found == {}, f"expected no finding, got {found!r}"


def case_47():
    repo, base = new_context_repo("case47")
    (repo / "copied.txt").write_text(
        "\n".join(INVENTED_GEN_LINES[:20]) + "\n", encoding="utf-8"
    )
    tip = commit_all(repo, "tip")
    result = rules(Context(repo, base, tip))
    failures = result[0][1]
    assert (
        len(failures) == 1
        and failures[0].startswith("copied translated code: copied.txt lines 1-")
    ), f"expected one copied-code failure, got {result!r}"


def case_48():
    repo, base = new_context_repo("case48")
    (repo / "own_shape.txt").write_text(
        "\n".join(NON_GEN_LINES) + "\n", encoding="utf-8"
    )
    tip = commit_all(repo, "tip")
    result = rules(Context(repo, base, tip))
    assert result == [("G5", [])], f"expected [('G5', [])], got {result!r}"


def case_49():
    repo, base = new_context_repo("case49", with_gen=False)
    (repo / "readme.txt").write_text("plain text\n", encoding="utf-8")
    tip = commit_all(repo, "tip")
    result = rules(Context(repo, base, tip))
    failures = result[0][1]
    assert (
        len(failures) == 1
        and "build/gen is missing: cannot scan for copied translated code"
        in failures[0]
    ), f"expected one missing-build-gen failure, got {result!r}"


def _hex_byte_lines(data, per_line=16):
    tokens = [f"0x{b:02X}" for b in data]
    return [
        ", ".join(tokens[i:i + per_line]) + ","
        for i in range(0, len(tokens), per_line)
    ]


def _prefix_hex_diff(data, marker):
    lines = ["--- a/blob.bin", "+++ b/blob.bin", "@@ -1,3 +1,3 @@"]
    lines.extend(f"{marker}{line}" for line in _hex_byte_lines(data))
    return "\n".join(lines) + "\n"


def case_50():
    data = FAKE_ROM[18000:18048]
    text = _prefix_hex_diff(data, "-")
    found = _scan_encoded(FAKE_ROM, text)
    assert "B1" in found, f"expected B1, got {found!r}"


def case_51():
    data = FAKE_ROM[18064:18112]
    text = _prefix_hex_diff(data, "+")
    found = _scan_encoded(FAKE_ROM, text)
    assert "B1" in found, f"expected B1, got {found!r}"


def case_52():
    data = FAKE_ROM[18128:18176]
    text = "\n".join("> " + line for line in _hex_byte_lines(data)) + "\n"
    found = _scan_encoded(FAKE_ROM, text)
    assert "B1" in found, f"expected B1, got {found!r}"


def case_53():
    data = FAKE_ROM[18192:18240]
    lines = [
        f"{number:6d}\t{line}"
        for number, line in enumerate(_hex_byte_lines(data), start=1)
    ]
    found = _scan_encoded(FAKE_ROM, "\n".join(lines) + "\n")
    assert "B1" in found, f"expected B1, got {found!r}"


def case_54():
    data = FAKE_ROM[18256:18304]
    lines = [
        f"{number}:{line}"
        for number, line in enumerate(_hex_byte_lines(data), start=123)
    ]
    found = _scan_encoded(FAKE_ROM, "\n".join(lines) + "\n")
    assert "B1" in found, f"expected B1, got {found!r}"


def case_55():
    data = FAKE_ROM[18320:18368]
    lines = ["+" + line for line in _hexdump_c(data).splitlines()]
    found = _scan_encoded(FAKE_ROM, "\n".join(lines) + "\n")
    assert "B1" in found, f"expected B1, got {found!r}"


def case_56():
    data = FAKE_ROM[18384:18432]
    words = [
        f"0x{(data[i] << 8) | data[i + 1]:04X}"
        for i in range(0, len(data), 2)
    ]
    lines = [
        "-" + ", ".join(words[i:i + 8]) + ","
        for i in range(0, len(words), 8)
    ]
    found = _scan_encoded(FAKE_ROM, "\n".join(lines) + "\n")
    assert "B2" in found, f"expected B2, got {found!r}"


def case_57():
    data = FAKE_ROM[18448:18496]
    tokens = [str(b) for b in data]
    lines = [
        ">" + ", ".join(tokens[i:i + 12]) + ","
        for i in range(0, len(tokens), 12)
    ]
    found = _scan_encoded(FAKE_ROM, "\n".join(lines) + "\n")
    assert "B3" in found, f"expected B3, got {found!r}"


def case_58():
    data = FAKE_ROM[18512:18560]
    lines = []
    parts = [data[i:i + 16] for i in range(0, len(data), 16)]
    for index, part in enumerate(parts):
        escaped = "".join(f"\\x{b:02X}" for b in part)
        line = f'+    "{escaped}"'
        if index == len(parts) - 1:
            line += ";"
        lines.append(line)
    found = _scan_encoded(FAKE_ROM, "\n".join(lines) + "\n")
    assert "ESC" in found, f"expected ESC, got {found!r}"


def case_59():
    lines = ["--- a/source.txt", "+++ b/source.txt", "@@ -1,20 +1,20 @@"]
    for i in range(40):
        marker = "-" if i % 2 == 0 else "+"
        lines.append(f"{marker}value_{i} = compute_step({i}) + offset_{i}")
    text = "\n".join(lines) + "\n"
    found = _scan_encoded(FAKE_ROM, text)
    assert found == {}, f"expected no finding, got {found!r}"
    assert find_listing_runs(text.splitlines()) == [], (
        f"expected no listing, got {find_listing_runs(text.splitlines())!r}"
    )


def case_60():
    lines = [
        "- ordinary prose item {i} for the markdown list".format(i=i)
        for i in range(20)
    ]
    text = "\n".join(lines) + "\n"
    found = _scan_encoded(FAKE_ROM, text)
    assert found == {}, f"expected no finding, got {found!r}"
    assert find_listing_runs(text.splitlines()) == [], (
        f"expected no listing, got {find_listing_runs(text.splitlines())!r}"
    )


def case_61():
    lines = _hex_byte_lines(FAKE_ROM[18576:18624])
    for opening in ("```", "```c"):
        text = "\n".join([opening, *lines, "```"]) + "\n"
        found = _scan_encoded(FAKE_ROM, text)
        assert "B1" in found, f"expected B1 for {opening!r}, got {found!r}"


def case_62():
    data = FAKE_ROM[18640:18688]
    text = "\n".join("> > " + line for line in _hex_byte_lines(data)) + "\n"
    found = _scan_encoded(FAKE_ROM, text)
    assert "B1" in found, f"expected B1, got {found!r}"


def case_63():
    data = FAKE_ROM[18704:18752]
    lines = [
        f"123\t{line}"
        for line in _hex_byte_lines(data)
    ]
    found = _scan_encoded(FAKE_ROM, "\n".join(lines) + "\n")
    assert "B1" in found, f"expected B1, got {found!r}"


def case_64():
    repo, base = new_context_repo(
        "case64", gen_text="\n".join(REALISTIC_GEN_LINES) + "\n"
    )
    (repo / "copied.txt").write_text(
        "\n".join(REALISTIC_GEN_LINES[:30]) + "\n", encoding="utf-8"
    )
    tip = commit_all(repo, "tip")
    result = rules(Context(repo, base, tip))
    failures = result[0][1]
    assert (
        len(failures) == 1
        and failures[0].startswith("copied translated code: copied.txt lines 1-")
    ), f"expected one copied-code failure, got {result!r}"


def _check_prefixed_copied_code(name, prefixer):
    repo, base = new_context_repo(
        name, gen_text="\n".join(REALISTIC_GEN_LINES) + "\n"
    )
    lines = [prefixer(index, line) for index, line in enumerate(REALISTIC_GEN_LINES[:30], start=1)]
    (repo / "copied.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
    tip = commit_all(repo, "tip")
    result = rules(Context(repo, base, tip))
    failures = result[0][1]
    assert (
        len(failures) == 1
        and failures[0].startswith("copied translated code: copied.txt lines 1-")
    ), f"expected one copied-code failure, got {result!r}"


def case_65():
    _check_prefixed_copied_code("case65", lambda n, line: f"{n}:{line}")


def case_66():
    _check_prefixed_copied_code("case66", lambda n, line: f"{n}\t{line}")


def case_67():
    _check_prefixed_copied_code("case67", lambda n, line: "+" + line)


def case_68():
    _check_prefixed_copied_code("case68", lambda n, line: "-" + line)


def case_69():
    _check_prefixed_copied_code("case69", lambda n, line: "> " + line)


def case_70():
    repo, base = new_context_repo("case70", with_gen=False)
    gen_dir = repo / "build" / "gen"
    gen_dir.mkdir(parents=True)
    (gen_dir / "gen_000.c").write_text(
        "    L_7D0000: INSN(0x007D0000, 28) {\n", encoding="utf-8"
    )
    (repo / "readme.txt").write_text("plain text\n", encoding="utf-8")
    tip = commit_all(repo, "tip")
    result = rules(Context(repo, base, tip))
    failures = result[0][1]
    assert len(failures) == 1 and "functions.json" in failures[0], (
        f"expected missing functions.json failure, got {result!r}"
    )
    (gen_dir / "functions.json").write_text(
        '{"functions": []}\n', encoding="utf-8"
    )
    result2 = rules(Context(repo, base, tip))
    failures2 = result2[0][1]
    assert len(failures2) == 1 and "10000" in failures2[0], (
        f"expected too-few-lines failure, got {result2!r}"
    )


def case_71():
    data = FAKE_ROM[19000:19048]
    rows = _hex_byte_lines(data)
    block_text = "\n".join(line + " /* 0100 */" for line in rows) + "\n"
    assert "B1" in _scan_encoded(FAKE_ROM, block_text), f"block comments missed: {_scan_encoded(FAKE_ROM, block_text)!r}"
    hash_text = "\n".join(line + " # row" for line in rows) + "\n"
    assert "B1" in _scan_encoded(FAKE_ROM, hash_text), f"hash comments missed: {_scan_encoded(FAKE_ROM, hash_text)!r}"
    tokens = [f"${b:02X}" for b in data]
    dc_rows = [
        "dc.b " + ",".join(tokens[i:i + 16]) + " ; row"
        for i in range(0, len(tokens), 16)
    ]
    dc_text = "\n".join(dc_rows) + "\n"
    assert "B1" in _scan_encoded(FAKE_ROM, dc_text), f"semicolon comments missed: {_scan_encoded(FAKE_ROM, dc_text)!r}"
    comment_text = "\n".join("// " + line for line in rows) + "\n"
    assert "B1" in _scan_encoded(FAKE_ROM, comment_text), f"commented-out array missed: {_scan_encoded(FAKE_ROM, comment_text)!r}"


def case_72():
    text = "\n".join([
        "/* ordinary prose and code example */",
        "# note about move and add values",
        "// comment mentioning 0x12 and words",
        "; assembly-style note only",
        "def helper(value):",
        "    return value + 1",
        "int total = count + 7;",
    ]) + "\n"
    found = _scan_encoded(FAKE_ROM, text)
    assert found == {}, f"expected no finding, got {found!r}"
    assert find_listing_runs(text.splitlines()) == [], (
        f"expected no listing, got {find_listing_runs(text.splitlines())!r}"
    )


def _python_bytes_repr(data, quote):
    parts = []
    for byte in data:
        char = chr(byte)
        if 32 <= byte < 127 and char not in ("\\", quote):
            parts.append(char)
        else:
            parts.append(f"\\x{byte:02X}")
    return "b" + quote + "".join(parts) + quote


def case_73():
    data1 = FAKE_ROM[19100:19148]
    data2 = FAKE_ROM[19160:19208]
    text = (
        "log_data = " + _python_bytes_repr(data1, "'") + "\n"
        "buffer = bytearray(" + _python_bytes_repr(data2, '"') + ")\n"
    )
    found = _scan_encoded(FAKE_ROM, text)
    assert "PYB" in found, f"expected PYB, got {found!r}"


def case_74():
    text = (
        'payload = b"ordinary text with no game bytes"\n'
        'buf = bytearray(b"another invented string 12345")\n'
    )
    found = _scan_encoded(FAKE_ROM, text)
    assert found == {}, f"expected no finding, got {found!r}"
    assert find_listing_runs(text.splitlines()) == [], (
        f"expected no listing, got {find_listing_runs(text.splitlines())!r}"
    )


def _little_endian_word_dump(data):
    lines = []
    for offset in range(0, len(data), 16):
        chunk = data[offset:offset + 16]
        words = [
            f"{chunk[i + 1]:02x}{chunk[i]:02x}"
            for i in range(0, len(chunk), 2)
        ]
        lines.append(f"{offset:07x} " + " ".join(words))
    return "\n".join(lines) + "\n"


def case_75():
    data1 = FAKE_ROM[19200:19248]
    data2 = FAKE_ROM[19264:19312]
    hexdump_text = _little_endian_word_dump(data1)
    od_text = _little_endian_word_dump(data2)
    found1 = _scan_encoded(FAKE_ROM, hexdump_text)
    assert "B2" in found1, f"expected B2 for hexdump, got {found1!r}"
    found2 = _scan_encoded(FAKE_ROM, od_text)
    assert "B2" in found2, f"expected B2 for od -x, got {found2!r}"


def case_76():
    other = random.Random(20261220).randbytes(48)
    dump_text = _little_endian_word_dump(other)
    assert _scan_encoded(FAKE_ROM, dump_text) == {}, (
        f"expected no finding for other words, got {_scan_encoded(FAKE_ROM, dump_text)!r}"
    )
    prose = "\n".join([
        "ordinary prose with 1234 5678 words",
        "int total = first + second;",
        "def helper(value):",
        "    return value * 3",
    ]) + "\n"
    assert _scan_encoded(FAKE_ROM, prose) == {}, (
        f"expected no finding in prose, got {_scan_encoded(FAKE_ROM, prose)!r}"
    )
    assert find_listing_runs(prose.splitlines()) == [], (
        f"expected no listing, got {find_listing_runs(prose.splitlines())!r}"
    )


def case_77():
    repo, base = new_context_repo(
        "case77", gen_text="\n".join(REALISTIC_GEN_LINES) + "\n"
    )
    lines = []
    for line in REALISTIC_GEN_LINES[:32]:
        lines.append(line)
        lines.append("}")
    (repo / "braced.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
    tip = commit_all(repo, "tip")
    result = rules(Context(repo, base, tip))
    failures = result[0][1]
    assert (
        len(failures) == 1
        and failures[0].startswith("copied translated code: braced.txt lines 1-")
    ), f"expected one copied-code failure, got {result!r}"


def case_78():
    _check_prefixed_copied_code(
        "case78", lambda n, line: f"build/gen/gen_007.c:{123 + n}:{line}"
    )


def case_79():
    repo, base = new_context_repo("case79")
    lines = [
        f"word:12: ordinary prose line {i} about the project notes."
        for i in range(20)
    ]
    (repo / "prose.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
    tip = commit_all(repo, "tip")
    result = rules(Context(repo, base, tip))
    assert result == [("G5", [])], f"expected [('G5', [])], got {result!r}"


def case_80():
    repo, base = new_context_repo("case80")
    (repo / "fixture.txt").write_text("plain text\n", encoding="utf-8")
    tip = commit_all(repo, "tip")

    def clean_environment():
        env = {
            key: value
            for key, value in os.environ.items()
            if not key.startswith("GIT_")
        }
        env["GIT_OPTIONAL_LOCKS"] = "0"
        return env

    class CleanContext(Context):
        def git(self, *args):
            return subprocess.run(
                ["git", "-C", str(self.repo), *args],
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
                env=clean_environment(),
                check=True,
            ).stdout

    baseline = rules(CleanContext(repo, base, tip))
    other = WORK / "case80-other"
    other.mkdir()
    git(other, "init", "-q")
    saved = os.environ.get("GIT_DIR")
    os.environ["GIT_DIR"] = str(other / ".git")
    try:
        with_git_dir = rules(CleanContext(repo, base, tip))
    finally:
        if saved is None:
            os.environ.pop("GIT_DIR", None)
        else:
            os.environ["GIT_DIR"] = saved
    assert with_git_dir == baseline, (
        f"expected same G5 result, baseline={baseline!r} with GIT_DIR={with_git_dir!r}"
    )


CASES = [
    ("no-hit-random", case_01),
    ("rom-run-inside-random", case_02),
    ("short-run-unaligned", case_03),
    ("hex-literals", case_04),
    ("dc-b", case_05),
    ("hex-words", case_06),
    ("decimal-list", case_07),
    ("base64-wrapped", case_08),
    ("low-entropy-skipped", case_09),
    ("listing-runs", case_10),
    ("prose-file", case_11),
    ("binary-rom-bytes", case_12),
    ("c-hex-array", case_13),
    ("pre-existing-c-array", case_14),
    ("listing-added", case_15),
    ("missing-rom", case_16),
    ("deleted-file", case_17),
    ("regex-pathological-gap", case_18),
    ("prose-long-spaces", case_19),
    ("quoted-name-ascii-control", case_20),
    ("quoted-name-non-ascii", case_21),
    ("quoted-name-tab", case_22),
    ("dummy-rom-rejected", case_23),
    ("sha1sums-missing-at-base", case_24),
    ("listing-bare-mnemonics", case_25),
    ("listing-comment-between-halves", case_26),
    ("listing-comment-every-fourth", case_27),
    ("listing-trailing-comments", case_28),
    ("listing-prose-not-found", case_29),
    ("listing-python-not-found", case_30),
    ("listing-markdown-not-found", case_31),
    ("window-coverage-35-bytes-offset-1", case_32),
    ("window-coverage-documented_miss_34_bytes", case_33),
    ("c-suffix-bytes", case_34),
    ("c-suffix-words", case_35),
    ("escapes-c-string", case_36),
    ("escapes-split-literals", case_37),
    ("contiguous-hex-string", case_38),
    ("contiguous-hex-xxd-p-lines", case_39),
    ("contiguous-hex-sha256-not-found", case_40),
    ("contiguous-hex-sha1-not-found", case_41),
    ("contiguous-hex-zeros-not-found", case_42),
    ("contiguous-hex-commit-id-not-found", case_43),
    ("hexdump-c-paste", case_44),
    ("xxd-paste", case_45),
    ("hexdump-xxd-not-rom", case_46),
    ("copied-translated-code", case_47),
    ("invented-shape-not-in-gen", case_48),
    ("build-gen-missing-fail-closed", case_49),
    ("line-prefix-diff-removed", case_50),
    ("line-prefix-diff-added", case_51),
    ("line-prefix-markdown-quote", case_52),
    ("line-prefix-cat-n", case_53),
    ("line-prefix-grep-n", case_54),
    ("line-prefix-hexdump-diff", case_55),
    ("line-prefix-words-diff", case_56),
    ("line-prefix-decimal-quote", case_57),
    ("line-prefix-escapes-diff", case_58),
    ("line-prefix-source-diff-not-found", case_59),
    ("line-prefix-markdown-bullets-not-found", case_60),
    ("line-prefix-markdown-code-fence", case_61),
    ("line-prefix-nested-quote", case_62),
    ("line-prefix-grep-tab", case_63),
    ("copied-translated-realistic-density", case_64),
    ("copied-translated-grep-n-prefix", case_65),
    ("copied-translated-cat-n-prefix", case_66),
    ("copied-translated-diff-plus-prefix", case_67),
    ("copied-translated-diff-minus-prefix", case_68),
    ("copied-translated-quote-prefix", case_69),
    ("build-gen-too-small-fails-closed", case_70),
    ("comment-gap-arrays", case_71),
    ("comment-gap-ordinary-code-not-found", case_72),
    ("python-bytes-literal", case_73),
    ("python-bytes-literal-code-not-found", case_74),
    ("little-endian-word-dumps", case_75),
    ("little-endian-word-dumps-not-rom", case_76),
    ("copied-translated-short-lines-skipped", case_77),
    ("copied-translated-grep-rn-prefix", case_78),
    ("copied-translated-grep-rn-prose-not-found", case_79),
    ("git-dir-ignored", case_80),
]


def main():
    if WORK.exists():
        shutil.rmtree(WORK)
    WORK.mkdir(parents=True)
    for number, (name, func) in enumerate(CASES, start=1):
        try:
            note = func()
        except Exception as exc:
            print(f"FAIL: check-landing-gate-rom case={number} {exc}")
            return 1
        suffix = f" ({note})" if note else ""
        print(f"case {number} {name}: ok{suffix}")
    print(f"PASS: check-landing-gate-rom cases={len(CASES)}")
    return 0


if __name__ == "__main__":
    try:
        code = main()
    finally:
        shutil.rmtree(WORK, ignore_errors=True)
    sys.exit(code)
