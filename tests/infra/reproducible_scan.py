import re
import subprocess
from pathlib import Path


def count_path_occurrences(path, needle):
    with open(path, "rb") as handle:
        return handle.read().count(needle)


def runpath_outside_store(path):
    proc = subprocess.run(["readelf", "-d", str(path)], capture_output=True, text=True)
    if proc.returncode != 0:
        return None, proc.stderr.strip() or f"readelf exit {proc.returncode}"
    outside = []
    for line in proc.stdout.splitlines():
        match = re.search(r"\(RUNPATH\).*Library runpath: \[(.*)\]", line)
        if not match:
            continue
        for entry in match.group(1).split(":"):
            if not entry.startswith("/nix/store/"):
                outside.append(entry)
    return outside, None


def scan(root, binaries, object_dirs=()):
    root = Path(root).resolve()
    needle = str(root).encode()
    missing = []
    readelf_errors = []
    per_binary = {}
    runpath_outside = []
    for relative in binaries:
        path = root / relative
        if not path.is_file():
            missing.append(relative)
            continue
        occurrences = count_path_occurrences(path, needle)
        per_binary[relative] = occurrences
        entries, error = runpath_outside_store(path)
        if error is not None:
            readelf_errors.append(f"{relative}: {error}")
            continue
        runpath_outside.extend(f"{relative}:{entry}" for entry in entries)
    missing_object_dirs = []
    objects_scanned = 0
    objects_with_path = []
    for relative in object_dirs:
        directory = root / relative
        if not directory.is_dir():
            missing_object_dirs.append(relative)
            continue
        for path in sorted(directory.rglob("*.o")):
            objects_scanned += 1
            if count_path_occurrences(path, needle):
                objects_with_path.append(str(path.relative_to(root)))
    return {
        "missing": missing,
        "readelf_errors": readelf_errors,
        "per_binary": per_binary,
        "path_occurrences": sum(per_binary.values()),
        "runpath_outside_store": len(runpath_outside),
        "runpath_details": runpath_outside,
        "missing_object_dirs": missing_object_dirs,
        "objects_scanned": objects_scanned,
        "objects_with_path": objects_with_path,
    }
