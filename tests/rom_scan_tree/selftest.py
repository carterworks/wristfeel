import hashlib
import os
import random
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TOOL = ROOT / "tools" / "rom_scan_tree.py"
WORK = ROOT / "build" / "work" / "rom-scan-tree-selftest"
FAKE_ROM = random.Random(20261214).randbytes(65536)

INVENTED_GEN_LINES = []
for _i in range(20):
    _address = 0x007A0000 + _i * 4
    INVENTED_GEN_LINES.append(
        f"    L_{_address:06X}: INSN(0x{_address:08X}, {28 + 14 * (_i % 5)}) {{"
    )
    INVENTED_GEN_LINES.append(
        f"        uint32_t value{_i} = rd32(0x{0x007B0000 + _i * 8:08X}u);"
    )


GEN_FILLER_LINES = [
    f"        uint32_t pad{_index} = rd16(0x{0x00800000 + _index * 4:08X}u);"
    for _index in range(10160)
]


def git(repo, *args):
    return subprocess.run(
        ["git", "-C", str(repo), *args],
        capture_output=True,
        text=True,
        check=True,
    ).stdout


def commit_all(repo, message):
    git(repo, "add", "-A")
    git(repo, "commit", "-q", "-m", message)
    return git(repo, "rev-parse", "HEAD").strip()


def new_repo(name, rom_bytes=None):
    repo = WORK / name
    if repo.exists():
        shutil.rmtree(repo)
    repo.mkdir(parents=True)
    git(repo, "init", "-q")
    git(repo, "config", "user.name", "selftest")
    git(repo, "config", "user.email", "selftest@example.invalid")
    git(repo, "config", "commit.gpgsign", "false")
    (repo / ".gitignore").write_text(
        "/rom/*\n!/rom/SHA1SUMS\n/build/\n", encoding="utf-8"
    )
    gen_dir = repo / "build" / "gen"
    gen_dir.mkdir(parents=True)
    needed = max(0, 10100 - len(INVENTED_GEN_LINES))
    (gen_dir / "gen_000.c").write_text(
        "\n".join(INVENTED_GEN_LINES + GEN_FILLER_LINES[:needed]) + "\n",
        encoding="utf-8",
    )
    (gen_dir / "functions.json").write_text(
        '{"functions": []}\n', encoding="utf-8"
    )
    rom = FAKE_ROM if rom_bytes is None else rom_bytes
    (repo / "rom").mkdir()
    (repo / "rom" / "ristar.md").write_bytes(rom)
    (repo / "rom" / "SHA1SUMS").write_text(
        f"{hashlib.sha1(rom).hexdigest()}  ristar.md\n", encoding="utf-8"
    )
    commit_all(repo, "base")
    return repo


def hex_file_text(data):
    return ", ".join(f"0x{b:02X}" for b in data) + "\n"


KNOWN_HEADERS = (
    "# Known findings of the whole-tree ROM-data scan. Each entry is a finding that was read and judged NOT to be ROM data.\n"
    "# A new entry needs the approval of the public interface (the project lead's channel to the owner). Workers and integrators never add one.\n"
    "# An entry is pinned to the file's content hash: when the file changes, the entry is stale, the scan fails, and the finding is judged again.\n"
    "# The landing gate's own per-pass rule has no such list.\n"
)


def known_entry(path, form, first, last, content, who="selftest", what="invented fixture"):
    raw = content.encode("utf-8") if isinstance(content, str) else content
    digest = hashlib.sha256(raw).hexdigest()
    return (
        f'{path} {form} {first}-{last} sha256={digest} '
        f'confirmed_by="{who}" what="{what}"'
    )


def run_tool_at(tool_path, repo, *extra):
    proc = subprocess.run(
        [sys.executable, str(tool_path), "--repo", str(repo), *extra],
        capture_output=True,
        text=True,
        cwd=str(ROOT),
    )
    lines = proc.stdout.strip().splitlines()
    last = lines[-1] if lines else ""
    return proc.returncode, proc.stdout, last


def run_tool(repo, *extra):
    return run_tool_at(TOOL, repo, *extra)


def parse_fields(line):
    fields = {}
    for token in line.split()[3:]:
        if "=" in token:
            key, value = token.split("=", 1)
            fields[key] = value
    return fields


def case_1():
    repo = new_repo("case1")
    code, output, last = run_tool(repo)
    assert code == 0, f"expected exit 0, got {code}: {last}"
    assert last.startswith("PASS: rom-scan-tree rev="), f"expected PASS, got {last}"
    assert "findings=0" in last and "known=0" in last, f"unexpected last line {last}"
    assert "cached=0" in last, f"expected cold cache, got {last}"


def case_2():
    repo = new_repo("case2")
    (repo / "blob.hex").write_text(
        hex_file_text(FAKE_ROM[10000:10048]), encoding="utf-8"
    )
    commit_all(repo, "add blob")
    code, output, last = run_tool(repo)
    assert code == 1, f"expected exit 1, got {code}: {last}"
    assert last.startswith("FAIL: rom-scan-tree rev="), f"expected FAIL, got {last}"
    assert "findings=1" in last and "blob.hex" in last, (
        f"expected one finding naming blob.hex, got {last}"
    )


def case_3():
    repo = new_repo("case3")
    content = hex_file_text(FAKE_ROM[10000:10048])
    (repo / "blob.hex").write_text(content, encoding="utf-8")
    commit_all(repo, "add blob")
    known = repo / "tests" / "rom_scan_tree" / "known.txt"
    known.parent.mkdir(parents=True)
    known.write_text(
        KNOWN_HEADERS + known_entry("blob.hex", "B1", 1, 1, content) + "\n",
        encoding="utf-8",
    )
    code, output, last = run_tool(repo)
    assert code == 0, f"expected exit 0, got {code}: {last}"
    assert last.startswith("PASS: rom-scan-tree rev="), f"expected PASS, got {last}"
    assert "findings=0" in last and "known=1" in last, (
        f"expected findings=0 known=1, got {last}"
    )


def case_4():
    repo = new_repo("case4")
    known = repo / "tests" / "rom_scan_tree" / "known.txt"
    known.parent.mkdir(parents=True)
    known.write_text(
        KNOWN_HEADERS + known_entry("gone.hex", "B1", 1, 1, b"") + "\n",
        encoding="utf-8",
    )
    code, output, last = run_tool(repo)
    assert code == 1, f"expected exit 1, got {code}: {last}"
    assert "stale known entry" in last, f"expected stale known entry, got {last}"


def case_5():
    repo = new_repo("case5")
    (repo / "blob.hex").write_text(
        hex_file_text(FAKE_ROM[10000:10048]), encoding="utf-8"
    )
    commit_all(repo, "add blob")
    code1, _out1, last1 = run_tool(repo)
    code2, _out2, last2 = run_tool(repo)
    assert code1 == 1 and code2 == 1, f"expected FAIL both runs: {last1} / {last2}"
    assert "findings=1" in last1 and "findings=1" in last2, (
        f"verdict changed: {last1} / {last2}"
    )
    fields1 = parse_fields(last1)
    fields2 = parse_fields(last2)
    files = fields2.get("files")
    assert files is not None and fields2.get("cached") == files, (
        f"expected every file cached on second run: {last2}"
    )
    assert fields1.get("cached") == "0", f"expected cold first run: {last1}"


def case_6():
    repo = new_repo("case6")
    (repo / "blob.hex").write_text(
        hex_file_text(FAKE_ROM[10000:10048]), encoding="utf-8"
    )
    commit_all(repo, "add blob")
    code1, _out1, last1 = run_tool(repo)
    assert code1 == 1, f"expected first run FAIL, got {last1}"
    new_rom = random.Random(999).randbytes(65536)
    (repo / "rom" / "ristar.md").write_bytes(new_rom)
    (repo / "rom" / "SHA1SUMS").write_text(
        f"{hashlib.sha1(new_rom).hexdigest()}  ristar.md\n", encoding="utf-8"
    )
    commit_all(repo, "change rom")
    code2, _out2, last2 = run_tool(repo)
    assert code2 == 0, f"expected second run PASS with new ROM, got {last2}"
    fields = parse_fields(last2)
    assert fields.get("cached") == "0", f"expected nothing cached: {last2}"
    assert "findings=0" in last2, f"expected no findings with new ROM: {last2}"


def case_7():
    repo = new_repo("case7")
    (repo / "rom" / "ristar.md").write_bytes(b"\x00" * 4096)
    code, output, last = run_tool(repo)
    assert code == 1, f"expected exit 1, got {code}: {last}"
    assert last.startswith("FAIL: rom-scan-tree "), f"expected FAIL, got {last}"
    assert "not the expected ROM" in last, f"expected ROM mismatch failure, got {last}"


def case_8():
    repo = new_repo("case8")
    (repo / "fixture space.hex").write_text(
        hex_file_text(FAKE_ROM[10000:10048]), encoding="utf-8"
    )
    (repo / "fixture-é.hex").write_text(
        hex_file_text(FAKE_ROM[11000:11048]), encoding="utf-8"
    )
    commit_all(repo, "add spaced and non-ascii fixtures")
    code, output, last = run_tool(repo)
    assert code == 1, f"expected exit 1, got {code}: {last}"
    assert "findings=2" in last, f"expected two findings, got {last}"
    assert "fixture space.hex" in output, (
        f"space-name finding absent from output: {output!r}"
    )
    assert "fixture-é.hex" in output, (
        f"non-ASCII finding absent from output: {output!r}"
    )


def case_9():
    repo = new_repo("case9")
    lines = [hex_file_text(FAKE_ROM[10000:10048])]
    original = "// marker A\n" + lines[0] + "// end\n"
    fixture = repo / "fixture.hex"
    fixture.write_text(original, encoding="utf-8")
    commit_all(repo, "add fixture")
    known = repo / "tests" / "rom_scan_tree" / "known.txt"
    known.parent.mkdir(parents=True)
    known.write_text(
        KNOWN_HEADERS + known_entry("fixture.hex", "B1", 2, 2, original) + "\n",
        encoding="utf-8",
    )
    code0, _out0, last0 = run_tool(repo)
    assert code0 == 0 and "known=1" in last0, (
        f"expected baseline PASS known=1, got {last0}"
    )
    changed = "// marker B\n" + lines[0] + "// end\n"
    fixture.write_text(changed, encoding="utf-8")
    commit_all(repo, "change one byte elsewhere")
    code, output, last = run_tool(repo)
    assert code == 1, (
        f"expected FAIL after one byte changed, got exit {code} {last}"
    )
    assert "stale known entry: fixture.hex content changed" in last, (
        f"expected content-changed stale failure, got {last}"
    )


def case_10():
    repo = new_repo("case10")
    content = hex_file_text(FAKE_ROM[10500:10548])
    (repo / "blob.hex").write_text(content, encoding="utf-8")
    commit_all(repo, "add blob")
    known = repo / "tests" / "rom_scan_tree" / "known.txt"
    known.parent.mkdir(parents=True)
    known.write_text(
        KNOWN_HEADERS + known_entry("blob.hex", "B1", 2, 2, content) + "\n",
        encoding="utf-8",
    )
    code, output, last = run_tool(repo)
    assert code == 1, f"expected exit 1, got {code}: {last}"
    assert "stale known entry" in last, f"expected stale known entry, got {last}"
    assert "unexpected finding blob.hex B1 1-1" in output, (
        f"expected finding not known, got {output!r}"
    )


def case_11():
    repo = new_repo("case11")
    digest = hashlib.sha256(b"x").hexdigest()
    variants = [
        (
            "missing",
            f'missing.hex B1 1-1 sha256={digest} confirmed_by="test"\n',
        ),
        (
            "unknown",
            f'missing.hex B1 1-1 sha256={digest} confirmed_by="test" '
            f'what="x" extra="y"\n',
        ),
        (
            "badsha",
            'missing.hex B1 1-1 sha256=not-a-sha confirmed_by="test" what="x"\n',
        ),
    ]
    for name, entry in variants:
        known = repo / "tests" / "rom_scan_tree" / f"known_{name}.txt"
        known.parent.mkdir(parents=True, exist_ok=True)
        known.write_text(entry, encoding="utf-8")
        code, output, last = run_tool(repo, "--known", str(known))
        assert code == 1, f"{name}: expected exit 1, got {code}: {last}"
        assert "malformed known entry: line 1" in last, (
            f"{name}: expected malformed known entry, got {last}"
        )


def case_12():
    repo = new_repo("case12")
    code0, _out0, last0 = run_tool(repo)
    assert code0 == 0, f"expected initial PASS, got {last0}"
    code1, _out1, last1 = run_tool(repo)
    assert code1 == 0, f"expected warm PASS, got {last1}"
    fields1 = parse_fields(last1)
    files = fields1.get("files")
    assert files is not None and fields1.get("cached") == files, (
        f"expected warm cache hit, got {last1}"
    )
    changed_dir = WORK / "case12_tool"
    tools_dir = changed_dir / "tools"
    tools_dir.mkdir(parents=True)
    changed_tool = tools_dir / "rom_scan_tree.py"
    changed_tool.write_bytes(TOOL.read_bytes() + b"\n")
    os.symlink(ROOT / "tools" / "landing_rules", tools_dir / "landing_rules")
    code2, _out2, last2 = run_tool_at(changed_tool, repo)
    assert code2 == 0, f"expected changed-tool PASS, got {last2}"
    fields2 = parse_fields(last2)
    assert fields2.get("cached") == "0", (
        f"expected changed tool to miss cache, got {last2}"
    )


def case_13():
    repo = new_repo("case13")
    custom = WORK / "case13_cache"
    if custom.exists():
        shutil.rmtree(custom)
    code0, _out0, last0 = run_tool(repo, "--cache-dir", str(custom))
    assert code0 == 0, f"expected cache-dir PASS, got {last0}"
    assert custom.is_dir() and any(custom.iterdir()), (
        f"expected cache-dir to be populated: {custom}"
    )
    files = parse_fields(last0).get("files")
    assert parse_fields(last0).get("cached") == "0", (
        f"expected cold cache-dir run, got {last0}"
    )
    code1, _out1, last1 = run_tool(repo, "--cache-dir", str(custom))
    assert code1 == 0, f"expected second cache-dir PASS, got {last1}"
    assert parse_fields(last1).get("cached") == files, (
        f"expected all files from custom cache, got {last1}"
    )
    assert not (repo / "build" / "rom_scan" / "cache").exists(), (
        "default cache directory should not be created"
    )


def case_14():
    repo = new_repo("case14")
    (repo / "fixture.txt").write_text("plain text\n", encoding="utf-8")
    commit_all(repo, "add fixture")
    cache_a = WORK / "case14-cache-a"
    cache_b = WORK / "case14-cache-b"
    for cache in (cache_a, cache_b):
        if cache.exists():
            shutil.rmtree(cache)
    code_a, _out_a, last_a = run_tool(repo, "--cache-dir", str(cache_a))
    other = WORK / "case14-other"
    other.mkdir()
    git(other, "init", "-q")
    env = os.environ.copy()
    env["GIT_DIR"] = str(other / ".git")
    proc = subprocess.run(
        [
            sys.executable,
            str(TOOL),
            "--repo",
            str(repo),
            "--cache-dir",
            str(cache_b),
        ],
        capture_output=True,
        text=True,
        cwd=str(ROOT),
        env=env,
    )
    lines = proc.stdout.strip().splitlines()
    last_b = lines[-1] if lines else ""
    assert code_a == proc.returncode, (
        f"expected same exit, without GIT_DIR={code_a} with GIT_DIR={proc.returncode}: {last_b}"
    )
    strip = lambda line: line.split(" seconds=")[0]
    assert strip(last_a) == strip(last_b), (
        f"expected same result, without GIT_DIR={last_a!r} with GIT_DIR={last_b!r}"
    )


CASES = [
    ("clean-tree", case_1),
    ("hex-finding-fails", case_2),
    ("known-finding-passes", case_3),
    ("stale-known-fails", case_4),
    ("second-run-cache", case_5),
    ("changed-rom-cache-miss", case_6),
    ("rom-mismatch-fails", case_7),
    ("spaced-and-non-ascii-names", case_8),
    ("known-content-changed-stale", case_9),
    ("known-wrong-range-stale", case_10),
    ("known-malformed-fails", case_11),
    ("changed-tool-misses-cache", case_12),
    ("cache-dir-option-honoured", case_13),
    ("git-dir-ignored", case_14),
]


def main():
    if WORK.exists():
        shutil.rmtree(WORK)
    WORK.mkdir(parents=True)
    for number, (name, func) in enumerate(CASES, start=1):
        try:
            func()
        except AssertionError as exc:
            print(f"FAIL: check-rom-scan-tree case={number} {exc}")
            return 1
        except Exception as exc:
            print(f"FAIL: check-rom-scan-tree case={number} {type(exc).__name__}: {exc}")
            return 1
        print(f"case {number} {name}: ok")
    print(f"PASS: check-rom-scan-tree cases={len(CASES)}")
    return 0


if __name__ == "__main__":
    try:
        code = main()
    finally:
        shutil.rmtree(WORK, ignore_errors=True)
    sys.exit(code)
