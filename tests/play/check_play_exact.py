#!/usr/bin/env python3
"""check-play-exact: ./play starts build/ristar and no hand-written code.

Every assignment to the game path and every command that starts the game names
build/ristar and nothing else; play, flake.nix, mk/web.mk and
tools/web_serve.py hold no guard string; build/ristar.objs holds no hand object.
"""

import re
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
GUARD_FILES = ("play", "flake.nix", "mk/web.mk", "tools/web_serve.py")
GUARD_STRINGS = ("ristar-decomp", "decomp-obj", "gen-decomp", "src/game/hand")
PATH_TOKEN = re.compile(r"(?:\./|\$\{root\}/|\$root/)?build/ristar[A-Za-z0-9_.-]*")
GAME_ASSIGN = re.compile(r"^\s*game=(\S.*)$")
ALLOWED_GAME = ("$root/build/ristar", "${root}/build/ristar")
CONTROL_DIR = ROOT / "build" / "work" / "side-build" / "play-exact"


def normalize_token(token):
    for prefix in ("./", "${root}/", "$root/"):
        if token.startswith(prefix):
            return token[len(prefix):]
    return token


def scan_launcher(text):
    problems = []
    assignments = 0
    for number, raw in enumerate(text.splitlines(), 1):
        stripped = raw.strip()
        if not stripped or stripped.startswith("#"):
            continue
        match = GAME_ASSIGN.match(raw)
        if match:
            assignments += 1
            value = match.group(1).strip()
            if value.startswith('"') and value.endswith('"'):
                value = value[1:-1]
            elif value.startswith("'") and value.endswith("'"):
                value = value[1:-1]
            if value not in ALLOWED_GAME:
                problems.append("line %d: game path assignment is %r, want build/ristar"
                                % (number, match.group(1)))
        if stripped.startswith(("say ", "complain ")):
            continue
        for token in PATH_TOKEN.findall(raw):
            if normalize_token(token) != "build/ristar":
                problems.append("line %d: command names %s, want only build/ristar"
                                % (number, token))
        if re.search(r"(?:exec|env\s+\S+)\s+.*\$game_argv", raw):
            continue
    if assignments == 0:
        problems.append("no assignment to the game path found")
    return problems


def scan_guards():
    problems = []
    for rel in GUARD_FILES:
        path = ROOT / rel
        if not path.is_file():
            problems.append("missing file %s" % rel)
            continue
        for number, line in enumerate(path.read_text(encoding="utf-8",
                                                    errors="replace").splitlines(), 1):
            for guard in GUARD_STRINGS:
                if guard in line:
                    problems.append("%s:%d contains guard string %s" % (rel, number, guard))
                    break
    return problems


def scan_record():
    problems = []
    path = ROOT / "build" / "ristar.objs"
    if not path.is_file():
        problems.append("missing build/ristar.objs")
        return problems, 0
    entries = [line.strip() for line in path.read_text(encoding="utf-8").splitlines()
               if line.strip()]
    if not entries:
        problems.append("empty build/ristar.objs")
    for entry in entries:
        if "/src/game/hand/" in entry or entry.startswith("src/game/hand/"):
            problems.append("build/ristar.objs holds hand object %s" % entry)
    return problems, len(entries)


def control_main():
    play_text = (ROOT / "play").read_text(encoding="utf-8")
    work = CONTROL_DIR
    if work.exists():
        shutil.rmtree(work)
    work.mkdir(parents=True)
    cases = []
    changed = play_text.replace('game="$root/build/ristar"',
                                'game="$root/build/ristar-decomp"')
    (work / "play-decomp").write_text(changed, encoding="utf-8")
    cases.append(("play-game-path-decomp", changed, "build/ristar"))
    fallback = play_text + '\nrun_fallback() {\n  exec "$root/build/ristar-trace" --rom "$rom" "$@"\n}\n'
    (work / "play-fallback").write_text(fallback, encoding="utf-8")
    cases.append(("play-fallback-binary", fallback, "build/ristar"))
    failed_as_expected = 0
    for name, text, expected in cases:
        problems = scan_launcher(text)
        if not problems:
            print("FAIL: check-play-exact control %s passed" % name)
            return 1
        matched = [problem for problem in problems if expected in problem]
        if not matched:
            print("FAIL: check-play-exact control %s failed for another reason: %s"
                  % (name, problems[0]))
            return 1
        failed_as_expected += 1
        print("ok %s failed: %s" % (name, matched[0]))
    print("PASS: check-play-exact-control cases=%d failed_as_expected=%d"
          % (len(cases), failed_as_expected))
    return 0


def main(argv):
    problems = []
    play_text = (ROOT / "play").read_text(encoding="utf-8")
    problems.extend(scan_launcher(play_text))
    problems.extend(scan_guards())
    record_problems, record_count = scan_record()
    problems.extend(record_problems)
    if problems:
        for problem in problems:
            print("error: %s" % problem)
        print("FAIL: check-play-exact %s" % problems[0])
        return 1
    control_problems = control_main()
    if control_problems:
        print("FAIL: check-play-exact controls failed")
        return 1
    print("PASS: check-play-exact launcher=build/ristar guards=4 controls=2 "
          "record_objects=%d" % record_count)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
