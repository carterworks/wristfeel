#!/usr/bin/env python3
"""Run one test suite: its checks in parallel, admitted by the machine-wide pool,
reported in table order, timed, held to its budget (docs/notes/test_speed.md).

    python3 tools/test_suite.py SUITE [--table tests/infra/checks.txt] [--budget S]
                                      [--times-dir DIR] [--only CHECK,...]

The table (tests/infra/checks.txt) is the one place that says, per check, its
suites, its memory weight, how it runs and what it reads.  The run has three phases:

1. `first` checks run one at a time (they rewrite files other checks read);
2. every prerequisite of the remaining checks is made with `make -j4` (compiles stay
   at -j4), so the parallel phase never builds a shared file twice;
3. the remaining checks run in parallel, each as `make <check>`, longest first (by
   the baseline tests/infra/test_times.txt), each holding one slot and its weight
   of the machine-wide pool (tools/slot_pool.py) while it runs.  A check that runs
   its own jobs (tools/run_jobs.py) inherits that slot for its first job and takes
   more from the pool for the others.  SERIAL=1 runs one check at a time.

Each check's output is printed whole, in table order, when it and every check
before it have finished, so a parallel run prints the same lines as SERIAL=1.
The last line is `PASS: <suite> ...` or `FAIL: <suite> ...`.
"""

import argparse
import datetime
import os
import re
import shutil
import subprocess
import sys
import threading
import time
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
ROOT = TOOLS.parent
sys.path.insert(0, str(TOOLS))
from run_jobs import Slots, default_parallel  # noqa: E402
from slot_pool import available_mb, pool_from_env  # noqa: E402
from test_times import read_times  # noqa: E402
import stamp_inputs  # noqa: E402

MAKE = ["make", "--no-print-directory"]
WORKTREE = ROOT
STAMPS = ROOT / "build" / "test-stamps"
# A paced check's game must wake on time every frame (check-sdl-audio fails when
# its queue runs dry); every other check only needs throughput, so it runs at a
# lower priority and the kernel serves the paced games first.
THROUGHPUT_NICE = 10


def load_table(path):
    checks = []
    for number, line in enumerate(Path(path).read_text(encoding="utf-8").splitlines(), 1):
        line = line.split("#", 1)[0].strip()
        if not line:
            continue
        fields = line.split()
        if len(fields) < 5:
            raise SystemExit(f"{path}:{number}: want NAME CPU WEIGHT_MB SUITES MODE [random] [nonzero=...]")
        name, cpu, weight, suites, mode = fields[:5]
        extra = fields[5:]
        random = "random" in extra
        exclusive = "exclusive" in extra
        nonzero = []
        for token in extra:
            if token == "random":
                continue
            if token == "exclusive":
                continue
            if token.startswith("nonzero="):
                nonzero.extend(field for field in token.split("=", 1)[1].split(",") if field)
                continue
            raise SystemExit(f"{path}:{number}: want NAME CPU WEIGHT_MB SUITES MODE [random] [exclusive] [nonzero=...]")
        checks.append({"name": name, "cpu": int(cpu), "weight": int(weight),
                       "suites": [] if suites == "-" else suites.split(","),
                       "mode": mode, "random": random, "exclusive": exclusive,
                       "nonzero": nonzero, "line": number})
    return checks


WEB_SHELL = ["nix", "develop", f"{ROOT}#web", "--command"]


def prerequisites(checks):
    output = subprocess.run(MAKE + ["-pq"] + checks, cwd=WORKTREE, capture_output=True, text=True).stdout
    wanted = set(checks)
    found = []
    for line in output.splitlines():
        head, sep, rest = line.partition(":")
        if sep and head in wanted and not rest.startswith("="):
            for item in rest.split():
                if item not in found and not item.startswith("check-") and item != "|":
                    found.append(item)
            wanted.discard(head)
    return found


def measured(label, times, command):
    return [sys.executable, str(ROOT / "tests" / "infra" / "measured.py"), label,
            "--times", str(times), "--"] + command


def check_command(check):
    command = MAKE + [check["name"]]
    if check["mode"] == "web":
        command = WEB_SHELL + command
    if check["mode"] != "paced":
        command = ["nice", "-n", str(THROUGHPUT_NICE)] + command
    return command


def value_is_zero(value):
    if value == "":
        return True
    if "/" in value:
        items = [item for item in re.split(r"[,\s]+", value) if item]
        if not items:
            return True
        for item in items:
            match = re.search(r"(\d+)/(\d+)$", item)
            if match and int(match.group(2)) == 0:
                return True
        return False
    try:
        return float(value) == 0
    except ValueError:
        return False


def validate_counts(check, log):
    fields = check.get("nonzero") or []
    if not fields:
        return None
    counts = {}
    for raw in reversed(log.read_text(errors="replace").splitlines()):
        line = raw.strip()
        if line.startswith("PASS:"):
            for token in line.split()[1:]:
                if "=" in token:
                    key, _, value = token.partition("=")
                    counts[key] = value
            break
    for field in fields:
        if field not in counts:
            return f"FAIL: {check['name']} passed but checked nothing: {field}=missing"
        if value_is_zero(counts[field]):
            return f"FAIL: {check['name']} passed but checked nothing: {field}={counts[field]}"
    return None


PICTURES_SCOPE = (
    "core-selection check only, replays no frame; the core parts and the sample are in the exact "
    "and exact-smoke-* suites; the whole corpus is ./dev suites-record WHOLE_CORPUS=1 or "
    "./dev check-ref-pictures-corpus"
)
WEB_SUITES = {"web", "web-module", "web-emit"}
TEST_NOT_RUN = (
    ("test-pictures", PICTURES_SCOPE),
    ("test-web", "analyze rewrites build/gen/used_ops.txt; run ./dev test-web"),
    ("test-web-module and test-web-emit", "they run in the web shell; run each on its own"),
    ("soak", "optional long checks; run ./dev soak"),
)
SEED = re.compile(r"(?:^|\s)seed=([^\s,;)]+)")


def seed_of(log):
    for raw in reversed(log.read_text(errors="replace").splitlines()):
        line = raw.strip()
        if line.startswith("PASS:"):
            match = SEED.search(line)
            return match.group(1) if match else None
    return None


def summary_suffix(suite, selected, outcomes, build_failed=False):
    unchanged = sum(1 for c in selected if c["name"] in outcomes and outcomes[c["name"]][2])
    ran = sum(1 for c in selected if c["name"] in outcomes and not outcomes[c["name"]][2])
    sampled = []
    for check in selected:
        entry = outcomes.get(check["name"])
        if not entry or entry[0] != 0:
            continue
        seed = seed_of(entry[1])
        if seed is not None:
            sampled.append((check["name"], seed))
    sampled_text = ""
    if sampled:
        sampled_text = " (" + ", ".join(f"{name} seed={seed}" for name, seed in sampled) + ")"
    if suite == "test":
        not_run = "; ".join(f"{name} ({reason})" for name, reason in TEST_NOT_RUN)
    else:
        not_run = "none"
    scope = ""
    if suite == "pictures":
        scope = f' scope="{PICTURES_SCOPE}"'
    suffix = (f" checks={len(selected)} ran={ran} unchanged={unchanged} "
              f"sampled={len(sampled)}{sampled_text} not_run={not_run}{scope}")
    if build_failed:
        suffix += " not_run:build_failed"
    return suffix


def run_check(check, times, log_dir, env=None, stamps=None, full=False):
    """Runs one check, or reports its last PASS when its declared inputs are
    unchanged (tools/stamp_inputs.py; FULL=1/yes/true always runs)."""
    name = check["name"]
    log = log_dir / f"{name}.log"
    patterns = (stamps or {}).get(name)
    stamp = STAMPS / name
    values = stamp_inputs.settings()
    narrowed = stamp_inputs.narrowed(values)
    key = stamp_inputs.key(name, patterns, WORKTREE, values) if patterns and not check.get("random") else None
    if key and not narrowed and not full and stamp.exists() and stamp.read_text().split("\n", 1)[0] == key:
        previous = stamp.read_text().split("\n", 1)[1]
        log.write_text(f"{name}: inputs unchanged since its last PASS (stamp {key[:12]}); "
                       f"FULL=1 runs it. Its output then:\n{previous}")
        with open(times, "a", encoding="utf-8") as table:
            table.write(f"{name} 0.0 0.0 0 0\n")
        return 0, log, True
    with open(log, "wb") as out:
        code = subprocess.call(measured(name, times, check_command(check)),
                               cwd=WORKTREE, stdout=out, stderr=subprocess.STDOUT,
                               stdin=subprocess.DEVNULL, env=env)
    if code == 0:
        verdicts = [line.strip() for line in log.read_text(errors="replace").splitlines()
                    if line.strip().startswith(("PASS:", "FAIL:"))]
        if not verdicts or not verdicts[-1].startswith("PASS:"):
            problem = f"FAIL: {name} exited 0 without a last PASS: line"
            if verdicts:
                problem += f" (last verdict: {verdicts[-1]})"
        else:
            problem = validate_counts(check, log)
        if problem:
            with open(log, "a", encoding="utf-8") as out:
                out.write(problem + "\n")
            code = 1
    if key and not narrowed:
        STAMPS.mkdir(parents=True, exist_ok=True)
        if code == 0:
            temporary = stamp.with_suffix(".tmp")
            temporary.write_text(key + "\n" + log.read_text(errors="replace"))
            os.replace(temporary, stamp)
        else:
            stamp.unlink(missing_ok=True)
    return code, log, False


def write_soak_record(times_dir, line):
    def git(*command):
        result = subprocess.run(["git"] + list(command), cwd=WORKTREE, capture_output=True, text=True)
        return result.stdout.strip() if result.returncode == 0 else ""
    commit = git("rev-parse", "HEAD")
    dirty = "yes" if git("status", "--porcelain", "--untracked-files=no") else "no"
    date = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    times_dir.mkdir(parents=True, exist_ok=True)
    (times_dir / "soak.txt").write_text(f"commit={commit} dirty={dirty}\ndate={date}\n{line}\n")



def record_state(root):
    build = (root / "build" / "ristar-headless").is_file()
    cache_root = root / "build" / "cache" / "captures"
    entries = len(list(cache_root.glob("*/*/MANIFEST")))
    latest = Path(os.environ.get("RISTAR_COVERAGE_LATEST") or
                  (root / "build" / "cache" / "coverage-latest"))
    measured = any(latest.glob("*.json")) or any(cache_root.glob("*/*/data/coverage.json.z"))
    return (f"state: build={'present' if build else 'absent'} "
            f"core_measure={'present' if measured else 'absent'} capture_cache_entries={entries}")


def record_line(ok, suites, checks, distinct, executed, listed, over, failed, unchanged,
                whole, hand, total, captures=0, name="suites-record"):
    if ok:
        return (f"PASS: {name} suites={suites} checks={checks} distinct={distinct} "
                f"executed={executed} listed={listed} budget=300 over_300=none unchanged={unchanged} "
                f"whole_corpus={whole} hand_corpus={hand} total_s={total:.0f} captures_made={captures}")
    return (f"FAIL: {name} suites={suites} checks={checks} distinct={distinct} "
            f"executed={executed} listed={listed} budget=300 over_300={over} failed={failed} "
            f"unchanged={unchanged} whole_corpus={whole} hand_corpus={hand} total_s={total:.0f} "
            f"captures_made={captures}")


def captures_made(text):
    total = 0
    for line in text.splitlines():
        if "reference captures:" not in line:
            continue
        match = re.search(r"(?:^|\s)captured=(\d+)", line)
        if match:
            total += int(match.group(1))
    return total


def line_field(text, name):
    match = re.search(rf"(?:^|\s){re.escape(name)}=([^\s,;)]+)", text)
    return match.group(1) if match else None


def failure_causes(suite, last, over_budget):
    causes = []
    prefix = f"FAIL: {suite} "
    if last.startswith(prefix):
        rest = last[len(prefix):]
        if rest.startswith("budget "):
            causes.append("budget")
        else:
            head = rest.split(" checks=", 1)[0].strip()
            if head:
                causes.extend(head.split())
    if "not_run:build_failed" in last and "not_run:build_failed" not in causes:
        causes.append("not_run:build_failed")
    if over_budget and "budget" not in causes and "over_300" not in causes:
        causes.append("over_300")
    return causes


def record_main(argv, name="suites-record", force_corpora=False):
    parser = argparse.ArgumentParser(prog=f"test_suite.py {name}")
    parser.add_argument("--table", default=str(ROOT / "tests" / "infra" / "checks.txt"))
    parser.add_argument("--inputs", default=str(stamp_inputs.INPUTS))
    parser.add_argument("--root", default=str(ROOT))
    parser.add_argument("--budget", type=float, default=300)
    parser.add_argument("--times-dir", default=str(ROOT / "build" / "test-times"))
    parser.add_argument("--baseline", default="tests/infra/test_times.txt")
    parser.add_argument("--whole-corpus", nargs="?", const="1", default="")
    parser.add_argument("--hand-corpus", nargs="?", const="1", default="")
    args = parser.parse_args(argv)
    if force_corpora:
        args.whole_corpus = "1"
        args.hand_corpus = "1"
    root = Path(args.root).resolve()
    table = load_table(args.table)
    suites = sorted({suite for check in table for suite in check["suites"] if suite != "soak"})
    suite_set = set(suites)
    listed = sum(1 for check in table for suite in check["suites"] if suite in suite_set)
    distinct = len({check["name"] for check in table
                    if any(suite in suite_set for suite in check["suites"])})
    print(record_state(root), flush=True)
    shutil.rmtree(root / "build" / "test-stamps", ignore_errors=True)
    bad_args = []
    if args.budget != 300:
        print(f"{name}: budget {args.budget:g} asked; the record judges against 300 fixed",
              flush=True)
        bad_args.append("budget")
    whole_bad = args.whole_corpus not in ("", "1")
    hand_bad = args.hand_corpus not in ("", "1")
    if whole_bad:
        print(f"{name}: WHOLE_CORPUS must be 1 or empty, got '{args.whole_corpus}'", flush=True)
    if hand_bad:
        print(f"{name}: HAND_CORPUS must be 1 or empty, got '{args.hand_corpus}'", flush=True)
    if whole_bad or hand_bad:
        failed_args = [name for name, bad in (("WHOLE_CORPUS", whole_bad), ("HAND_CORPUS", hand_bad))
                       if bad]
        print(record_line(False, len(suites), listed, distinct, 0, listed, "none",
                          ",".join(failed_args), 0,
                          "FAIL" if whole_bad else "not_run",
                          "FAIL" if hand_bad else "not_run", 0.0, 0, name=name))
        return 1
    whole_wanted = args.whole_corpus == "1"
    hand_wanted = args.hand_corpus == "1"
    whole_status = "not_run"
    hand_status = "not_run"
    rows = []
    over = []
    failed = []
    total_s = 0.0
    total_captures = 0
    executed = 0
    unchanged_total = 0
    child_env = dict(os.environ, FULL="1")
    for suite in suites:
        checks = sum(1 for check in table if suite in check["suites"])
        load = Path("/proc/loadavg").read_text().split()[0]
        mem = available_mb()
        start = time.monotonic()
        command = [sys.executable, str(TOOLS / "test_suite.py"), suite,
                   "--table", args.table, "--inputs", args.inputs, "--root", str(root),
                   "--times-dir", args.times_dir, "--baseline", args.baseline,
                   "--budget", "300"]
        result = subprocess.run(command, cwd=root, stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT, text=True, env=child_env)
        seconds = time.monotonic() - start
        total_s += seconds
        if result.stdout:
            sys.stdout.write(result.stdout)
            sys.stdout.flush()
        captured = captures_made(result.stdout)
        total_captures += captured
        lines = [line.strip() for line in result.stdout.splitlines() if line.strip()]
        last = lines[-1] if lines else ""
        if last.startswith(f"FAIL: {suite} budget "):
            suite_executed = checks
            executed += checks
        else:
            ran_field = line_field(last, "ran")
            suite_executed = int(ran_field) if ran_field and ran_field.isdigit() else 0
            executed += suite_executed
            unchanged_field = line_field(last, "unchanged")
            unchanged_total += int(unchanged_field) if unchanged_field and unchanged_field.isdigit() else checks
        over_budget = seconds > 300 or last.startswith(f"FAIL: {suite} budget ")
        if over_budget:
            over.append(suite)
        if result.returncode != 0 and not last.startswith(f"FAIL: {suite} budget "):
            failed.append(suite)
        verdict = "PASS" if result.returncode == 0 and not over_budget else "FAIL"
        causes = failure_causes(suite, last, over_budget)
        rows.append((suite, checks, suite_executed, seconds, load, mem, captured, over_budget,
                     verdict, causes, last))
    if whole_wanted:
        load = Path("/proc/loadavg").read_text().split()[0]
        mem = available_mb()
        start = time.monotonic()
        result = subprocess.run(MAKE + ["check-ref-pictures-corpus"], cwd=root,
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        seconds = time.monotonic() - start
        total_s += seconds
        if result.stdout:
            sys.stdout.write(result.stdout)
            sys.stdout.flush()
        captured = captures_made(result.stdout)
        total_captures += captured
        lines = [line.strip() for line in result.stdout.splitlines() if line.strip()]
        last = lines[-1] if lines else ""
        whole_status = "PASS" if result.returncode == 0 and last.startswith("PASS:") else "FAIL"
        rows.append(("check-ref-pictures-corpus", 1, 1, seconds, load, mem, captured, False,
                     whole_status, [] if whole_status == "PASS" else ["whole_corpus"], last))
    if hand_wanted:
        load = Path("/proc/loadavg").read_text().split()[0]
        mem = available_mb()
        start = time.monotonic()
        result = subprocess.run(MAKE + ["check-hand-corpus"], cwd=root,
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        seconds = time.monotonic() - start
        total_s += seconds
        if result.stdout:
            sys.stdout.write(result.stdout)
            sys.stdout.flush()
        captured = captures_made(result.stdout)
        total_captures += captured
        lines = [line.strip() for line in result.stdout.splitlines() if line.strip()]
        last = lines[-1] if lines else ""
        hand_status = "PASS" if result.returncode == 0 and last.startswith("PASS:") else "FAIL"
        rows.append(("check-hand-corpus", 1, 1, seconds, load, mem, captured, False,
                     hand_status, [] if hand_status == "PASS" else ["hand_corpus"], last))
    table_lines = ["# suites-record table: suite checks executed seconds budget over verdict failures load_start mem_available_mb captures_made last_line"]
    for suite, checks, suite_executed, seconds, load, mem, captured, over_budget, verdict, causes, last in rows:
        table_lines.append(
            f"{suite} {checks} {suite_executed} {seconds:.1f} budget=300 over={'yes' if over_budget else 'no'} "
            f"{verdict} failures={','.join(causes) if causes else 'none'} "
            f"load_start={load} mem_available_mb={mem} captures_made={captured} last_line={last}")
    text = "\n".join(table_lines) + "\n"
    out = root / "build" / "test-times" / "suites-record.txt"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(text, encoding="utf-8")
    sys.stdout.write(text)
    print(f"{name}: table written to {out}")
    if bad_args:
        failed.extend(bad_args)
    ok = (bool(suites) and not over and not failed and unchanged_total == 0
          and executed == listed and whole_status != "FAIL" and hand_status != "FAIL")
    print(record_line(ok, len(suites), listed, distinct, executed, listed,
                      ",".join(over) or "none", ",".join(failed) or "none",
                      unchanged_total, whole_status, hand_status, total_s, total_captures,
                      name=name))
    return 0 if ok else 1

def main(argv):
    if argv and argv[0] in ("suites-record", "landing-record"):
        name = argv[0]
        return record_main(argv[1:], name=name, force_corpora=(name == "landing-record"))
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("suite")
    parser.add_argument("--table", default=str(ROOT / "tests" / "infra" / "checks.txt"))
    parser.add_argument("--inputs", default=str(stamp_inputs.INPUTS))
    parser.add_argument("--root", default=str(ROOT),
                        help="the tree whose make targets run (check-test-infra's sandbox)")
    parser.add_argument("--budget", type=float, default=300)
    parser.add_argument("--times-dir", default=str(ROOT / "build" / "test-times"))
    parser.add_argument("--baseline", default="tests/infra/test_times.txt")
    parser.add_argument("--only", help="comma-separated checks of the suite to run")
    args = parser.parse_args(argv)
    full_value = os.environ.get("FULL", "")
    if full_value in ("1", "yes", "true"):
        full_run = True
    elif full_value in ("", "0"):
        full_run = False
    else:
        print(f"FAIL: FULL has the unknown value {full_value}")
        return 1
    global WORKTREE, STAMPS
    WORKTREE = Path(args.root).resolve()
    STAMPS = WORKTREE / "build" / "test-stamps"
    times_dir = Path(args.times_dir)

    table = load_table(args.table)
    if args.suite == "test":
        # web runs in its own shell, after `analyze` has rewritten build/gen/used_ops.txt,
        # which web-check reads as a stale module that make will not relink: test-web
        # runs on its own, as web-check did before the suites.
        selected = [c for c in table if set(c["suites"]) - {"soak", "pictures"} - WEB_SUITES]
    else:
        selected = [c for c in table if args.suite in c["suites"]]
    if args.only:
        only = set(args.only.split(","))
        selected = [c for c in selected if c["name"] in only]
    if not selected:
        line = f"FAIL: {args.suite} has no checks in {args.table}"
        if args.suite == "soak":
            write_soak_record(times_dir, line)
        print(line)
        return 1

    times_dir.mkdir(parents=True, exist_ok=True)
    times = times_dir / f"{args.suite}.txt"
    times.write_text("")
    start_state = times_dir / f"{args.suite}.start"
    subprocess.check_call([sys.executable, str(TOOLS / "test_times.py"), "start", str(start_state)])
    log_dir = WORKTREE / "build" / "test-logs" / args.suite
    log_dir.mkdir(parents=True, exist_ok=True)

    failed = []
    outcomes = {}
    first = [c for c in selected if c["mode"] == "first"]
    rest = [c for c in selected if c["mode"] != "first"]
    build_failed = False
    for check in first:
        print(f"== {check['name']}", flush=True)
        code, log, unchanged = run_check(check, times, log_dir, full=full_run)
        outcomes[check["name"]] = (code, log, unchanged)
        sys.stdout.write(log.read_text(errors="replace"))
        if code != 0:
            failed.append(check["name"])
            if check["name"] == "build":
                build_failed = True

    # The checks of a suite run side by side, so whatever two of them would build is built here first.
    for label, shell, in_group in (
            ("prerequisites", [], lambda check: check["mode"] != "web"),
            ("web-prerequisites", WEB_SHELL, lambda check: check["mode"] == "web")):
        group = [check["name"] for check in rest if in_group(check)]
        prereqs = prerequisites(group) if group and not failed else []
        if not prereqs:
            continue
        print(f"== {label} ({len(prereqs)})", flush=True)
        code = subprocess.call(measured(label, times, shell + MAKE + ["-j4"] + prereqs), cwd=WORKTREE,
                               stdin=subprocess.DEVNULL)
        if code != 0:
            failed.append(label)

    stamps = stamp_inputs.declared(args.inputs)
    pool = pool_from_env()
    serial = os.environ.get("SERIAL") == "1"
    if pool and not serial:
        slots = Slots(len(rest) or 1, 1 << 30, pool=pool)
    else:
        slots = Slots(1 if serial else default_parallel(), pool=False)
    local_slots = Slots(1 if serial else default_parallel(), pool=False)
    expected = {row[0]: row[1] for row in read_times(args.baseline)}
    results = {}
    done = {c["name"]: threading.Event() for c in rest}

    def worker(check, token):
        gate = local_slots if check.get("exclusive") else slots
        try:
            env = gate.child_env(token)
            if check.get("exclusive"):
                env.pop("RISTAR_POOL_INHERITED", None)
            results[check["name"]] = run_check(check, times, log_dir, env, stamps,
                                               full=full_run)
        finally:
            gate.release(check["weight"], token)
            done[check["name"]].set()

    def starter():
        for check in sorted(rest, key=lambda c: -expected.get(c["name"], 10)):
            gate = local_slots if check.get("exclusive") else slots
            token = gate.acquire(check["weight"], expected.get(check["name"], 10),
                                 f"{args.suite}:{check['name']}", check["cpu"])
            threading.Thread(target=worker, args=(check, token), daemon=True).start()

    if not failed:
        threading.Thread(target=starter, daemon=True).start()
        for check in rest:
            done[check["name"]].wait()
            code, log, unchanged = results[check["name"]]
            outcomes[check["name"]] = (code, log, unchanged)
            print(f"== {check['name']}", flush=True)
            sys.stdout.write(log.read_text(errors="replace"))
            if code != 0:
                failed.append(check["name"])
            sys.stdout.flush()

    report = subprocess.call([sys.executable, str(TOOLS / "test_times.py"), "report", str(times),
                              "--start", str(start_state), "--suite", args.suite,
                              "--baseline", args.baseline, "--budget", str(args.budget),
                              "--out", str(times_dir / f"{args.suite}-table.txt")])
    suffix = summary_suffix(args.suite, selected, outcomes, build_failed=build_failed)
    if failed:
        line = f"FAIL: {args.suite} {' '.join(failed)}{suffix}"
        if args.suite == "soak":
            write_soak_record(times_dir, line)
        print(line)
        return 1
    if report != 0:
        return 1
    line = f"PASS: {args.suite}{suffix}"
    if args.suite == "soak":
        write_soak_record(times_dir, line)
    print(line)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
