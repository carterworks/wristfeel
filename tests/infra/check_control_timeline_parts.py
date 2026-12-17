#!/usr/bin/env python3
"""Control for the split of check-play-timeline-control: the whole check is a
soak-only row and its parts are timed rows, every one exclusive, no two parts in
one suite; each target's mk/play.mk recipe runs the real
tests/play/check_play_timeline_control.sh in a sandbox whose check_play.sh and
sleep only record what they were asked to run.  Every planted case and every
wait of the whole check must be run by exactly one part, and each target's last
line must begin with its own name.  Two planted scripts, one whose dev-shell part
runs nothing and one whose game-start part also runs the dev_shell plant, are
caught."""

import argparse
import os
import re
import shlex
import shutil
import subprocess
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(Path(__file__).resolve().parent))
import planted_variants

WHOLE = "check-play-timeline-control"
SCRIPT = "tests/play/check_play_timeline_control.sh"
RECIPE = re.compile(r"slot_pool\.py exclusive (\S+) -- bash " + re.escape(SCRIPT) + r" (.*)$")

FAKE_CHECK_PLAY = r"""#!/usr/bin/env bash
value="${PLAY_CHECK_TIMELINE_CONTROL:-}"
mode="${value%%:*}"
rest="${value#*:}"
name="${rest%%:*}"
echo "plant $mode:$name" >>"$CONTROL_TRACE"
echo "case fake_$name: ok"
echo "check-play timeline case=$name launcher=0.1s dev_shell=0.1s game_first_line=never session_line=never stuck_in=$mode"
if [ "$mode" = game_start ]; then
  echo "check-play stuck-proc: case=$name pid=1 ppid=0 exe=python3 comm=quiet-game state=S threads=1 age_s=55"
  echo "check-play stuck-thread: pid=1 tid=1 comm=quiet-game state=S syscall=clock_nanosleep fd=-"
else
  echo "check-play stuck-proc: case=$name pid=1 ppid=0 exe=bash comm=timeline_exec state=S threads=1 age_s=55"
fi
echo "FAIL: check-play case $name: the game never named its session file within 55 s"
exit 1
"""

FAKE_SLEEP = """#!/usr/bin/env bash
echo "sleep $*" >>"$CONTROL_TRACE"
"""


def read_rows(root):
    rows = {}
    for line in (root / "tests" / "infra" / "checks.txt").read_text(encoding="utf-8").splitlines():
        fields = line.split("#", 1)[0].split()
        if len(fields) >= 5 and (fields[0] == WHOLE or fields[0].startswith(WHOLE + "-")):
            rows[fields[0]] = {"suites": fields[3].split(","), "exclusive": "exclusive" in fields[5:]}
    return rows


def read_recipes(root, targets):
    lines = (root / "mk" / "play.mk").read_text(encoding="utf-8").splitlines()
    found = {}
    for index, line in enumerate(lines):
        target = line.split(":", 1)[0]
        if target in targets and line.startswith(target + ":") and index + 1 < len(lines):
            match = RECIPE.search(lines[index + 1])
            if match:
                args = shlex.split(match.group(2))
                found[target] = (match.group(1), args[4] if len(args) > 4 else "all")
    return found


def table_failures(rows, recipes):
    failures = []
    parts = sorted(name for name in rows if name != WHOLE)
    if WHOLE not in rows:
        return [f"tests/infra/checks.txt has no {WHOLE} row"], parts
    if rows[WHOLE]["suites"] != ["soak"]:
        failures.append(f"{WHOLE} is in {','.join(rows[WHOLE]['suites'])}, want soak only")
    if len(parts) < 2:
        failures.append(f"{WHOLE} has {len(parts)} part rows, want at least 2")
    for name in [WHOLE] + parts:
        if not rows[name]["exclusive"]:
            failures.append(f"{name} lost its exclusive mark")
        if name not in recipes:
            failures.append(f"mk/play.mk has no slot_pool.py exclusive recipe running {SCRIPT} for {name}")
        elif recipes[name][0] != name:
            failures.append(f"{name}'s recipe takes the display lock as {recipes[name][0]}")
    seen = {}
    for name in parts:
        if "soak" in rows[name]["suites"]:
            failures.append(f"{name} is in soak, want a timed suite")
        for suite in rows[name]["suites"]:
            if suite in seen:
                failures.append(f"exclusive parts {seen[suite]} and {name} share suite {suite}")
            seen[suite] = name
    return failures, parts


def run_target(script, work, target, part):
    sandbox = work / target
    shutil.rmtree(sandbox, ignore_errors=True)
    (sandbox / "tests" / "play").mkdir(parents=True)
    (sandbox / "bin").mkdir()
    (sandbox / "tests" / "play" / "check_play.sh").write_text(FAKE_CHECK_PLAY, encoding="utf-8")
    fake_sleep = sandbox / "bin" / "sleep"
    fake_sleep.write_text(FAKE_SLEEP, encoding="utf-8")
    fake_sleep.chmod(0o755)
    trace = sandbox / "trace.txt"
    trace.write_text("")
    env = {"PATH": f"{sandbox / 'bin'}:{os.environ.get('PATH', '')}", "CONTROL_TRACE": str(trace)}
    command = ["bash", str(script), "launcher", "weston", str(sandbox), "no_core_dump.so"]
    if part != "all":
        command.append(part)
    result = subprocess.run(command, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                            text=True, timeout=60)
    lines = [line.strip() for line in result.stdout.splitlines() if line.strip()]
    return result.returncode, lines[-1] if lines else "", trace.read_text().splitlines()


def split_failures(script, work, parts, recipes):
    failures = []
    runs = {}
    for name in [WHOLE] + parts:
        if name not in recipes:
            continue
        code, last, trace = run_target(script, work, name, recipes[name][1])
        runs[name] = trace
        if code != 0 or not last.startswith(f"PASS: {name} "):
            failures.append(f"{name} (part {recipes[name][1]}) exited {code} last={last!r}")
    if WHOLE not in runs:
        return failures, Counter()
    whole = Counter(runs[WHOLE])
    plants = sorted(item for item in whole if item.startswith("plant "))
    if not plants:
        failures.append(f"{WHOLE} ran no planted case")
    combined = Counter()
    for name in parts:
        combined.update(runs.get(name, []))
    for item in sorted(set(whole) | set(combined)):
        runners = [name for name in parts if item in runs.get(name, [])]
        if item.startswith("plant ") and len(runners) != 1:
            failures.append(f"{item[6:]} of {WHOLE} is run by {len(runners)} parts"
                            f" ({','.join(runners) or 'none'}), want exactly 1")
        elif combined[item] != whole[item]:
            failures.append(f"'{item}' runs {combined[item]} times in the parts and {whole[item]} in {WHOLE}")
    return failures, whole


def control(root, script, work):
    rows = read_rows(root)
    recipes = read_recipes(root, set(rows))
    failures, parts = table_failures(rows, recipes)
    more, whole = split_failures(script, work, parts, recipes)
    return failures + more, parts, whole


def main(argv):
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default=str(ROOT))
    parser.add_argument("--work", default=None)
    args = parser.parse_args(argv)
    root = Path(args.root).resolve()
    work = Path(args.work) if args.work else root / "build" / "work" / "control-timeline-parts"
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    failures, parts, whole = control(root, root / SCRIPT, work / "real")
    if failures:
        for failure in failures:
            print(f"FAIL: control-timeline-parts {failure}")
        return 1
    caught = []
    for variant in ("timeline-part-drops-plant", "timeline-part-duplicates-plant"):
        planted = work / f"{variant}.sh"
        planted_variants.write_timeline_part_variant(variant, root / SCRIPT, planted)
        planted_failures, _, _ = control(root, planted, work / variant)
        named = [failure for failure in planted_failures if " is run by " in failure]
        if not named:
            print(f"FAIL: control-timeline-parts planted {variant} was not caught as a case run by"
                  f" no part or by two: {planted_failures}")
            return 1
        line = f"FAIL: control-timeline-parts {named[0]}"
        print(f"planted fault caught {variant}: {line}")
        caught.append(line)
    plants = sum(count for item, count in whole.items() if item.startswith("plant "))
    waits = sum(count for item, count in whole.items() if item.startswith("sleep "))
    print(f"PASS: control-timeline-parts parts={len(parts)} plants={plants} waits={waits} "
          f"each_plant_in_one_part=yes planted_caught={len(caught)}/2")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
