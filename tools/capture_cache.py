#!/usr/bin/env python3
"""Content-addressed cache of reference captures (docs/notes/test_speed.md).

A capture is a pure function of the files it is made from (the reference binary,
the ROM, the movie, the tool that runs it) and of its arguments.  The key is the
SHA-256 of all of them, so an entry can never be stale: any changed byte gives a
different key and a miss.  Every stored file is zlib-compressed and listed in the
entry's MANIFEST with the SHA-256 of its uncompressed bytes; the MANIFEST ends
with a checksum of itself.  A read that fails any of these raises CacheCorrupt and
the caller deletes the entry and captures again: a damaged entry is never used.

REFRESH=1 makes every lookup miss, so the captures are made again and replace the
stored ones.  The cache lives in build/cache/, which `./dev clean` keeps
(the Makefile's clean target) because no entry can outlive its inputs.

    python3 tools/capture_cache.py verify [ROOT]   check every entry, list damaged ones
    python3 tools/capture_cache.py prune DAYS [ROOT]   delete entries unused for DAYS days
"""

import fcntl
import hashlib
import os
import shutil
import sys
import tempfile
import time
import zlib
from contextlib import contextmanager
from pathlib import Path

FORMAT = "capture-cache 1"
DEFAULT_ROOT = Path("build/cache/captures")


class CacheCorrupt(Exception):
    pass


def file_sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as source:
        for block in iter(lambda: source.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def refresh_requested():
    return os.environ.get("REFRESH") == "1"


def make_key(kind, files, args):
    """files: name -> path whose content defines the capture; args: the capture's arguments."""
    lines = [FORMAT, f"kind {kind}"]
    for name in sorted(files):
        lines.append(f"file {name} {file_sha256(files[name])}")
    lines.append("args " + " ".join(str(arg) for arg in args))
    text = "\n".join(lines) + "\n"
    return hashlib.sha256(text.encode()).hexdigest(), text


def _manifest_text(rows):
    body = "".join(f"{sha} {name}\n" for name, sha in sorted(rows.items()))
    return body + "self " + hashlib.sha256(body.encode()).hexdigest() + "\n"


def _parse_manifest(text):
    body, sep, last = text.rpartition("self ")
    if not sep or hashlib.sha256(body.encode()).hexdigest() + "\n" != last:
        raise CacheCorrupt("MANIFEST checksum")
    rows = {}
    for line in body.splitlines():
        sha, _, name = line.partition(" ")
        if len(sha) != 64 or not name:
            raise CacheCorrupt(f"MANIFEST line {line!r}")
        rows[name] = sha
    return rows


class Entry:
    def __init__(self, path, rows):
        self.path = path
        self.rows = rows

    def has(self, name):
        return name in self.rows

    def read(self, name):
        try:
            data = zlib.decompress((self.path / "data" / (name + ".z")).read_bytes())
        except (OSError, zlib.error) as error:
            raise CacheCorrupt(f"{self.path.name}/{name}: {error}") from None
        if hashlib.sha256(data).hexdigest() != self.rows[name]:
            raise CacheCorrupt(f"{self.path.name}/{name}: content does not match its checksum")
        return data

    def extract(self, name, destination):
        tmp = Path(str(destination) + ".tmp")
        tmp.write_bytes(self.read(name))
        tmp.replace(destination)


class CaptureCache:
    def __init__(self, root=DEFAULT_ROOT):
        self.root = Path(root)

    def entry_dir(self, key):
        return self.root / key[:2] / key

    @contextmanager
    def locked(self, key):
        """Serialises writers and readers of one entry, across processes and checkouts."""
        lock_path = self.root / key[:2] / f"{key}.lock"
        lock_path.parent.mkdir(parents=True, exist_ok=True)
        with open(lock_path, "a") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            try:
                yield
            finally:
                fcntl.flock(lock, fcntl.LOCK_UN)

    def open(self, key, on_damaged=None):
        """The verified entry, or None on a miss.  Call inside locked(key)."""
        if refresh_requested():
            return None
        path = self.entry_dir(key)
        try:
            text = (path / "MANIFEST").read_text(encoding="utf-8")
        except FileNotFoundError:
            return None
        try:
            entry = Entry(path, _parse_manifest(text))
            try:
                stored_key_text = (path / "key.txt").read_bytes()
            except FileNotFoundError:
                raise CacheCorrupt(f"{path.name}/key.txt: missing") from None
            if hashlib.sha256(stored_key_text).hexdigest() != key:
                raise CacheCorrupt(f"{path.name}/key.txt: does not match the requested key")
            for name in entry.rows:
                if not (path / "data" / (name + ".z")).is_file():
                    raise CacheCorrupt(f"{path.name}/{name}: missing")
        except CacheCorrupt as error:
            print(f"capture-cache: damaged entry {path.name}: {error}; capturing again", flush=True)
            if on_damaged is not None:
                on_damaged(error)
            self.drop(key)
            return None
        os.utime(path / "MANIFEST")
        return entry

    def drop(self, key):
        shutil.rmtree(self.entry_dir(key), ignore_errors=True)

    def store(self, key, key_text, files, replace=False):
        """Adds files (name -> bytes) to the entry, or replaces it.  Call inside locked(key)."""
        path = self.entry_dir(key)
        rows = {}
        if not replace and (path / "MANIFEST").is_file():
            try:
                rows = _parse_manifest((path / "MANIFEST").read_text(encoding="utf-8"))
            except CacheCorrupt:
                replace = True
        if replace:
            self.drop(key)
            rows = {}
        (path / "data").mkdir(parents=True, exist_ok=True)
        (path / "key.txt").write_text(key_text, encoding="utf-8")
        for name, data in files.items():
            target = path / "data" / (name + ".z")
            target.parent.mkdir(parents=True, exist_ok=True)
            with tempfile.NamedTemporaryFile(dir=target.parent, delete=False) as tmp:
                tmp.write(zlib.compress(data, 6))
            os.replace(tmp.name, target)
            rows[name] = hashlib.sha256(data).hexdigest()
        with tempfile.NamedTemporaryFile("w", dir=path, delete=False, encoding="utf-8") as tmp:
            tmp.write(_manifest_text(rows))
        os.replace(tmp.name, path / "MANIFEST")
        return Entry(path, rows)


def verify_all(root):
    damaged = 0
    count = 0
    for manifest in sorted(Path(root).glob("*/*/MANIFEST")):
        count += 1
        try:
            entry = Entry(manifest.parent, _parse_manifest(manifest.read_text(encoding="utf-8")))
            for name in entry.rows:
                entry.read(name)
        except CacheCorrupt as error:
            damaged += 1
            print(f"damaged: {manifest.parent} {error}")
    print(f"capture-cache: entries={count} damaged={damaged}")
    return 1 if damaged else 0


def prune(days, root):
    limit = time.time() - days * 86400
    removed = 0
    for manifest in sorted(Path(root).glob("*/*/MANIFEST")):
        if manifest.stat().st_mtime < limit:
            shutil.rmtree(manifest.parent, ignore_errors=True)
            removed += 1
    print(f"capture-cache: removed {removed} entries unused for {days} days")
    return 0


if __name__ == "__main__":
    if len(sys.argv) >= 2 and sys.argv[1] == "verify":
        sys.exit(verify_all(sys.argv[2] if len(sys.argv) > 2 else DEFAULT_ROOT))
    if len(sys.argv) >= 3 and sys.argv[1] == "prune":
        sys.exit(prune(float(sys.argv[2]), sys.argv[3] if len(sys.argv) > 3 else DEFAULT_ROOT))
    print(__doc__)
    sys.exit(2)
