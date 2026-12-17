#!/usr/bin/env python3
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import reproducible_scan

BINARIES = [
    "build/ristar",
    "build/ristar-headless",
    "build/ristar-trace",
    "build/oracle/refemu",
]
OBJECT_DIRS = ["build/game-obj", "build/game-obj-trace"]


def main():
    root = Path(__file__).resolve().parents[2]
    result = reproducible_scan.scan(root, BINARIES, OBJECT_DIRS)
    if result["missing"]:
        print("FAIL: check-reproducible-build missing=" + ",".join(result["missing"]))
        return 1
    if result["readelf_errors"]:
        print("FAIL: check-reproducible-build readelf=" + ",".join(result["readelf_errors"]))
        return 1
    if result["path_occurrences"]:
        details = ",".join(f"{name}:{count}" for name, count in result["per_binary"].items() if count)
        print(f"FAIL: check-reproducible-build path_in_binary={details}")
        return 1
    if result["runpath_outside_store"]:
        print("FAIL: check-reproducible-build runpath_outside_store=" + ",".join(result["runpath_details"]))
        return 1
    if result["missing_object_dirs"]:
        print("FAIL: check-reproducible-build missing_objects_dir=" + ",".join(result["missing_object_dirs"]))
        return 1
    if result["objects_with_path"]:
        print("FAIL: check-reproducible-build path_in_objects=" + ",".join(result["objects_with_path"]))
        return 1
    print(
        f"PASS: check-reproducible-build binaries={len(BINARIES)} path_occurrences={result['path_occurrences']} "
        f"objects_scanned={result['objects_scanned']} runpath_outside_store={result['runpath_outside_store']}"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
