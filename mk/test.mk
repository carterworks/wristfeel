# Which checks run in which suite, their memory weight and how they run:
# tests/infra/checks.txt, the one list (docs/notes/test_speed.md).
TEST_SUITES := test-translate test-translator test-translate-surface test-platform test-exact test-exact-smoke-menu test-exact-smoke-round1 test-exact-smoke-round2-held test-exact-smoke-round2-held-late test-exact-smoke-round2-sound test-exact-other test-exact-hand test-play test-play-input test-play-timeline test-play-session test-play-audio test-decomp test-decomp-verifier test-decomp-hand test-repro test-web test-web-module test-web-emit test-fast test-pictures
TEST_BUDGET ?= 300
TEST_FAST_BUDGET ?= 120

# Every suite writes its per-check times to build/test-times/<suite>.txt and its
# table to build/test-times/<suite>-table.txt (the integrator copies the table of
# `test` into the pass log).  The baseline tests/infra/test_times.txt is the last
# landed pass's, written only by the integrator:
#   ./dev -- python3 tools/test_times.py baseline build/test-times/test.txt > tests/infra/test_times.txt

.PHONY: test soak suites-record landing-record $(TEST_SUITES) check-difftest check-test-infra check-stamp-inputs quiet-machine

check-test-infra:
	@bash tests/infra/check_test_infra.sh

# Every stamped check (tests/infra/check_inputs.txt) run under strace: FAIL when one
# reads a repository file its inputs do not cover.  Slow (each check runs whole);
# part of ./dev soak.
check-stamp-inputs:
	@python3 tools/stamp_inputs.py trace $$(awk '!/^#/ && NF { print $$1 }' tests/infra/check_inputs.txt | sort -u)

check-difftest:
	+@$(MAKE) --no-print-directory difftest FAMILY=all CYCLES=1 ACCESS=1 ODD=1 IMASK=1
	@echo "PASS: check-difftest"

quiet-machine:
	@python3 tools/quiet_machine.py

# Runs every check at once with no total budget: the per-suite budgets belong to
# ./dev test-<suite> and the run of record, and ./dev test's measured time is recorded
# in docs/notes/test_speed.md.
test:
	@python3 tools/test_suite.py test --budget 0

# One suite after another, every suite but soak; WHOLE_CORPUS=1 adds the exact
# whole-corpus picture check after them and HAND_CORPUS=1 the hand-corpus check;
# any value other than 1 or empty is an error.  It writes its table under build/
# and ends with PASS/FAIL: suites-record (docs/notes/test_speed.md).
suites-record:
	@python3 tools/test_suite.py suites-record --budget $(TEST_BUDGET) \
	  --whole-corpus "$(WHOLE_CORPUS)" --hand-corpus "$(HAND_CORPUS)"

landing-record:
	@python3 tools/test_suite.py landing-record

test-fast:
	+@python3 tools/test_suite.py fast --budget $(TEST_FAST_BUDGET)

$(filter-out test-fast,$(TEST_SUITES)):
	@python3 tools/test_suite.py $(patsubst test-%,%,$@) --budget $(TEST_BUDGET)

check-movies-long-floor: $(HEADLESS_BIN) $(ORACLE)/refemu
	@python3 tools/ref_pictures.py --game $(HEADLESS_BIN) --reference $(ORACLE)/refemu \
	  --rom $(ROM) --floors sound=tests/ref_pictures/floors_long_sound.txt \
	  --floors held=tests/ref_pictures/floors_long.txt --config sound \
	  --label check-movies-long-floor \
	  --cache $(BUILD)/cache/captures --work $(BUILD)/check-movies-long-floor

soak:
	+@python3 tools/test_suite.py soak --budget 0
