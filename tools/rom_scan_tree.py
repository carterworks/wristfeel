"""Scan every tracked file at a commit (or in the working tree) with rule G5's forms."""

import argparse
import concurrent.futures
import hashlib
import json
import os
import re
import subprocess
import sys
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from tools.landing_rules import rom_data


class ScanError(Exception):
    pass


def run_git(repo, args, text=False):
    env = {
        key: value
        for key, value in os.environ.items()
        if not key.startswith("GIT_")
    }
    env["GIT_OPTIONAL_LOCKS"] = "0"
    proc = subprocess.run(
        ["git", "-C", str(repo), *args],
        capture_output=True,
        env=env,
    )
    if proc.returncode != 0:
        detail = proc.stderr.decode("utf-8", errors="replace").strip()
        raise ScanError(f"git {' '.join(args)} failed: {detail}")
    if text:
        return proc.stdout.decode("utf-8", errors="replace")
    return proc.stdout


def resolve_commit(repo, rev):
    try:
        out = run_git(repo, ["rev-parse", "--verify", f"{rev}^{{commit}}"], text=True)
    except ScanError:
        raise ScanError(f"cannot resolve rev {rev}")
    return out.strip()


def read_expected_rom_sha1(repo):
    sums = Path(repo) / "rom" / "SHA1SUMS"
    try:
        text = sums.read_text(encoding="utf-8")
    except OSError:
        raise ScanError("rom/SHA1SUMS missing")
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
    raise ScanError("rom/SHA1SUMS has no entry for ristar.md")


def load_rom(repo):
    path = Path(repo) / "rom" / "ristar.md"
    try:
        rom = path.read_bytes()
    except OSError:
        raise ScanError("rom/ristar.md is missing")
    expected = read_expected_rom_sha1(repo)
    actual = hashlib.sha1(rom).hexdigest()
    if actual != expected:
        raise ScanError("rom/ristar.md is not the expected ROM")
    return rom, actual


def load_gen_lines(repo):
    gen_lines, error = rom_data._gen_line_status(repo)
    if error is not None:
        raise ScanError(error)
    return gen_lines


def gen_lines_digest(gen_lines):
    joined = "\n".join(sorted(gen_lines)).encode("utf-8")
    return hashlib.sha256(joined).hexdigest()


def encoded_line_range(rom, text, kind, fallback_line):
    runs = rom_data._runs_for_kind(text, kind)
    matched_lines = []
    for blob, lines in runs:
        hits = rom_data._scan_bytes(rom, blob, lambda _window: False)
        for off, _rom_off in hits:
            matched_lines.extend(lines[off:off + rom_data.WINDOW])
    if matched_lines:
        return min(matched_lines), max(matched_lines)
    return fallback_line, fallback_line


def scan_content(rom, gen_lines, data):
    findings = []
    raw_hits = rom_data._scan_bytes(rom, data, lambda _window: False)
    if raw_hits:
        first_off = min(off for off, _rom in raw_hits)
        last_off = max(off for off, _rom in raw_hits) + rom_data.WINDOW
        first_line = data[:first_off].count(b"\n") + 1
        last_line = data[:max(first_off, last_off - 1)].count(b"\n") + 1
        findings.append(("raw", first_line, last_line))
    text = data.decode("utf-8", errors="ignore")
    encoded = rom_data._scan_encoded(rom, text)
    for kind in sorted(encoded):
        _count, first_line = encoded[kind]
        first, last = encoded_line_range(rom, text, kind, first_line)
        findings.append((kind, first, last))
    for start, count in rom_data._listing_runs(text.splitlines()):
        findings.append(("listing", start + 1, start + count))
    for start, last in rom_data._copied_translated_ranges(gen_lines, text):
        findings.append(("copied", start, last))
    findings.sort(key=lambda item: (item[0], item[1], item[2]))
    return findings


def _parse_known_fields(rest, line_no):
    fields = {}
    pos = 0
    length = len(rest)
    while pos < length:
        while pos < length and rest[pos] in " \t":
            pos += 1
        if pos >= length:
            break
        match = re.match(r"([A-Za-z_][A-Za-z0-9_]*)=", rest[pos:])
        if match is None:
            raise ScanError(f"malformed known entry: line {line_no}")
        key = match.group(1)
        pos += match.end()
        if pos < length and rest[pos] == '"':
            end = rest.find('"', pos + 1)
            if end == -1:
                raise ScanError(f"malformed known entry: line {line_no}")
            value = rest[pos + 1:end]
            pos = end + 1
            quoted = True
        else:
            start = pos
            while pos < length and rest[pos] not in " \t":
                pos += 1
            if pos == start:
                raise ScanError(f"malformed known entry: line {line_no}")
            value = rest[start:pos]
            quoted = False
        if key in fields:
            raise ScanError(f"malformed known entry: line {line_no}")
        fields[key] = (value, quoted)
    if set(fields) != {"sha256", "confirmed_by", "what"}:
        raise ScanError(f"malformed known entry: line {line_no}")
    sha_value, sha_quoted = fields["sha256"]
    if sha_quoted or re.fullmatch(r"[0-9a-fA-F]{64}", sha_value) is None:
        raise ScanError(f"malformed known entry: line {line_no}")
    for name in ("confirmed_by", "what"):
        value, quoted = fields[name]
        if not quoted or not value:
            raise ScanError(f"malformed known entry: line {line_no}")
    return sha_value.lower(), fields["confirmed_by"][0], fields["what"][0]


def parse_known(path):
    entries = []
    if path is None:
        return entries
    try:
        text = path.read_text(encoding="utf-8")
    except OSError:
        raise ScanError(f"cannot read known file {path}")
    for line_no, raw in enumerate(text.splitlines(), start=1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split(None, 3)
        if len(parts) != 4:
            raise ScanError(f"malformed known entry: line {line_no}")
        path_part, form, lines, rest = parts
        if "-" not in lines:
            raise ScanError(f"malformed known entry: line {line_no}")
        first, last = lines.split("-", 1)
        if not first.isdigit() or not last.isdigit():
            raise ScanError(f"malformed known entry: line {line_no}")
        first_i, last_i = int(first), int(last)
        if first_i < 1 or last_i < first_i:
            raise ScanError(f"malformed known entry: line {line_no}")
        sha_value, confirmed_by, what = _parse_known_fields(rest, line_no)
        entries.append(
            {
                "path": path_part,
                "form": form,
                "first": first_i,
                "last": last_i,
                "sha256": sha_value,
                "confirmed_by": confirmed_by,
                "what": what,
                "line": line_no,
            }
        )
    return entries


def list_rev_files(repo, rev):
    output = run_git(repo, ["ls-tree", "-r", "-z", rev])
    files = []
    for record in output.split(b"\0"):
        if not record:
            continue
        meta, sep, raw_path = record.partition(b"\t")
        if not sep:
            raise ScanError("malformed ls-tree output")
        fields = meta.decode("ascii", errors="replace").split()
        if len(fields) < 3:
            raise ScanError("malformed ls-tree entry")
        _mode, kind, oid = fields[0], fields[1], fields[2]
        if kind != "blob":
            continue
        path = raw_path.decode("utf-8", errors="surrogateescape")
        files.append((path, oid))
    return files


def list_worktree_files(repo):
    output = run_git(repo, ["ls-files", "-z"])
    paths = []
    for record in output.split(b"\0"):
        if record:
            paths.append(record.decode("utf-8", errors="surrogateescape"))
    return paths


def git_blob_oid(data):
    header = b"blob " + str(len(data)).encode("ascii") + b"\0"
    return hashlib.sha1(header + data).hexdigest()


def worker_scan(
    item,
    rom,
    gen_lines,
    gen_digest,
    rom_sha1,
    rom_data_sha,
    tool_sha,
    cache_dir,
    lock,
):
    path, oid, data_loader = item
    try:
        data = data_loader()
    except (OSError, ScanError) as exc:
        raise ScanError(f"cannot read {path}: {exc}")
    if oid is None:
        oid = git_blob_oid(data)
    material = (
        f"{oid}\n{rom_data_sha}\n{rom_sha1}\n{gen_digest}\n{tool_sha}\n"
    ).encode("ascii")
    key = hashlib.sha256(material).hexdigest()
    cache_file = cache_dir / f"{key}.json"
    cached_findings = None
    with lock:
        if cache_file.is_file():
            try:
                payload = json.loads(cache_file.read_text(encoding="utf-8"))
                cached_findings = [
                    (entry[0], int(entry[1]), int(entry[2]))
                    for entry in payload["findings"]
                ]
            except (OSError, ValueError, KeyError, TypeError, IndexError):
                cached_findings = None
    content_sha = hashlib.sha256(data).hexdigest()
    if cached_findings is not None:
        return path, cached_findings, True, content_sha
    findings = scan_content(rom, gen_lines, data)
    with lock:
        cache_dir.mkdir(parents=True, exist_ok=True)
        tmp = cache_file.with_name(
            f"{cache_file.name}.{os.getpid()}.{threading.get_ident()}.tmp"
        )
        tmp.write_text(
            json.dumps({"findings": [list(entry) for entry in findings]}),
            encoding="utf-8",
        )
        os.replace(tmp, cache_file)
    return path, findings, False, content_sha


def default_known(repo):
    candidate = Path(repo) / "tests" / "rom_scan_tree" / "known.txt"
    if candidate.is_file():
        return candidate
    return None


def main(argv=None):
    parser = argparse.ArgumentParser(prog="rom_scan_tree.py")
    parser.add_argument("--repo", default=".")
    parser.add_argument("--rev", default="HEAD")
    parser.add_argument("--cache", default=None)
    parser.add_argument("--cache-dir", dest="cache_dir", default=None)
    parser.add_argument("--jobs", type=int, default=2)
    parser.add_argument("--known", default=None)
    parser.add_argument("--worktree", action="store_true")
    args = parser.parse_args(argv)

    repo = Path(args.repo).resolve()
    start = time.monotonic()
    try:
        jobs = max(1, min(int(args.jobs), 4))
        if args.worktree:
            rev_commit = resolve_commit(repo, "HEAD")
        else:
            rev_commit = resolve_commit(repo, args.rev)
        short_rev = rev_commit[:12]
        rom, rom_sha1 = load_rom(repo)
        gen_lines = load_gen_lines(repo)
        gen_digest = gen_lines_digest(gen_lines)
        rom_data_path = Path(rom_data.__file__).resolve()
        rom_data_sha = hashlib.sha256(rom_data_path.read_bytes()).hexdigest()
        tool_sha = hashlib.sha256(Path(__file__).resolve().read_bytes()).hexdigest()
        cache_value = args.cache_dir or args.cache or "build/rom_scan/cache"
        cache_dir = Path(cache_value)
        if not cache_dir.is_absolute():
            cache_dir = repo / cache_dir
        if args.known is None:
            known_path = default_known(repo)
        else:
            known_path = Path(args.known)
            if not known_path.is_absolute():
                known_path = Path.cwd() / known_path
            if not known_path.is_file():
                raise ScanError(f"cannot read known file {known_path}")
        known_entries = parse_known(known_path)

        items = []
        if args.worktree:
            for path in list_worktree_files(repo):
                full = repo / path

                def loader(full=full):
                    try:
                        return full.read_bytes()
                    except OSError as exc:
                        raise ScanError(str(exc))

                items.append((path, None, loader))
        else:
            for path, oid in list_rev_files(repo, rev_commit):
                def loader(repo=repo, oid=oid):
                    return run_git(repo, ["cat-file", "blob", oid])

                items.append((path, oid, loader))

        lock = threading.Lock()
        results = []
        errors = []
        cached_count = 0
        with concurrent.futures.ThreadPoolExecutor(max_workers=jobs) as pool:
            futures = [
                pool.submit(
                    worker_scan,
                    item,
                    rom,
                    gen_lines,
                    gen_digest,
                    rom_sha1,
                    rom_data_sha,
                    tool_sha,
                    cache_dir,
                    lock,
                )
                for item in items
            ]
            for future in futures:
                try:
                    path, findings, cached, content_sha = future.result()
                except ScanError as exc:
                    errors.append(str(exc))
                    continue
                results.append((path, findings, content_sha))
                if cached:
                    cached_count += 1
        if errors:
            raise ScanError(sorted(errors)[0])

        all_findings = []
        content_shas = {}
        for path, findings, content_sha in results:
            content_shas[path] = content_sha
            for form, first, last in findings:
                all_findings.append((path, form, first, last))
        all_findings.sort(key=lambda item: (item[0], item[1], item[2], item[3]))

        matched_known = 0
        stale = []
        known_keys = set()
        for entry in known_entries:
            key = (
                entry["path"],
                entry["form"],
                f"{entry['first']}-{entry['last']}",
            )
            matching = [
                item
                for item in all_findings
                if (item[0], item[1], f"{item[2]}-{item[3]}") == key
            ]
            if not matching:
                stale.append(
                    f"stale known entry: {entry['path']} {entry['form']} "
                    f"{entry['first']}-{entry['last']}"
                )
                continue
            actual_sha = content_shas.get(entry["path"])
            if actual_sha is None or actual_sha != entry["sha256"]:
                stale.append(f"stale known entry: {entry['path']} content changed")
                continue
            known_keys.add(key)
            matched_known += 1
        unexpected = [
            item
            for item in all_findings
            if (item[0], item[1], f"{item[2]}-{item[3]}") not in known_keys
        ]

        elapsed = time.monotonic() - start
        for path, form, first, last in unexpected:
            print(f"rom-scan-tree: unexpected finding {path} {form} {first}-{last}")
        if stale:
            for item in stale:
                print(f"rom-scan-tree: {item}")
            print(f"FAIL: rom-scan-tree {stale[0]}")
            return 1
        if unexpected:
            path, form, first, last = unexpected[0]
            print(
                f"FAIL: rom-scan-tree rev={short_rev} findings={len(unexpected)} "
                f"first={path}:{form}:{first}-{last} files={len(items)} "
                f"cached={cached_count} known={matched_known} "
                f"seconds={elapsed:.2f}"
            )
            return 1
        print(
            f"PASS: rom-scan-tree rev={short_rev} files={len(items)} "
            f"cached={cached_count} findings=0 known={matched_known} "
            f"seconds={elapsed:.2f}"
        )
        return 0
    except ScanError as exc:
        print(f"FAIL: rom-scan-tree {exc}")
        return 1


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except ScanError as exc:
        print(f"FAIL: rom-scan-tree {exc}")
        raise SystemExit(1)
