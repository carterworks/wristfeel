#!/usr/bin/env python3
import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import reproducible_scan


def main():
    root = Path(__file__).resolve().parents[2]
    source = root / "build" / "ristar"
    if not source.is_file():
        print("FAIL: check-reproducible-build-control missing=build/ristar")
        return 1
    work = root / "build" / "work" / "check-reproducible-build-control"
    work.mkdir(parents=True, exist_ok=True)
    scratch = work / "ristar-path-appended"
    shutil.copyfile(source, scratch)
    with open(scratch, "ab") as handle:
        handle.write(str(root).encode())
    result = reproducible_scan.scan(root, [str(scratch.relative_to(root))])
    if result["missing"]:
        print("FAIL: check-reproducible-build-control missing=" + ",".join(result["missing"]))
        return 1
    if result["readelf_errors"]:
        print("FAIL: check-reproducible-build-control readelf=" + ",".join(result["readelf_errors"]))
        return 1
    if result["path_occurrences"] < 1:
        print("FAIL: check-reproducible-build-control scan_missed_appended_path")
        return 1
    print(
        f"PASS: check-reproducible-build-control binaries=1 path_occurrences={result['path_occurrences']} "
        f"objects_scanned={result['objects_scanned']} runpath_outside_store={result['runpath_outside_store']}"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
