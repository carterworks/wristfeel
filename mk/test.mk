TEST_CHECKS := check-analysis-unit check-db check-cycles check-decode \
  check-difftest-selftest check-difftest check-platform-core \
  check-hand-helpers \
  check-platform-sched check-platform-vdp-io check-backend-sdl check-audio-bounded check-play check-local-kept \
  check-vdp-render check-line-redraw check-ramcode check-ram-trampoline check-worklist \
  check-game-objects-selftest check-game-objects analyze check-translate check-indirect-surface check-callgraph-tables check-clean-build \
  check-sync-lists check-verify-tree check-verify-leaf check-rig-defer check-hand check-movies \
  check-platform-render check-ref-pictures check-game-sound check-sdl-audio \
  check-sdl-input check-session check-trap-report check-timing-lead check-deferral-empty \
  check-timing-vectors check-timing-lead-rig check-clean check-test-infra

# The per-check time table of the last run (the integrator copies it into the
# pass log); TEST_TIMES_BASELINE holds the last landed pass's, written only by the
# integrator with `tools/test_times.py baseline $(TEST_TIMES_RUN) > $(TEST_TIMES_BASELINE)`.
TEST_TIMES_DIR := $(BUILD)/test-times
TEST_TIMES_RUN := $(TEST_TIMES_DIR)/test.txt
TEST_TIMES_TABLE := $(TEST_TIMES_DIR)/test-table.txt
TEST_TIMES_BASELINE := tests/infra/test_times.txt

.PHONY: test check-difftest check-test-infra

check-test-infra:
	@bash tests/infra/check_test_infra.sh

check-difftest:
	+@$(MAKE) --no-print-directory difftest FAMILY=all CYCLES=1 ACCESS=1 ODD=1 IMASK=1
	@echo "PASS: check-difftest"

test:
	@mkdir -p $(TEST_TIMES_DIR); : >$(TEST_TIMES_RUN); \
	python3 tools/test_times.py start $(TEST_TIMES_DIR)/test.start
	+@python3 tests/infra/measured.py build --times $(TEST_TIMES_RUN) -- $(MAKE) --no-print-directory build
	@set -e; n=0; failed=; \
	for t in $(TEST_CHECKS); do \
	  echo "== $$t"; \
	  if ! python3 tests/infra/measured.py $$t --times $(TEST_TIMES_RUN) -- $(MAKE) --no-print-directory $$t; then \
	    failed=$$t; break; \
	  fi; \
	  n=$$((n+1)); \
	done; \
	python3 tools/test_times.py report $(TEST_TIMES_RUN) --start $(TEST_TIMES_DIR)/test.start \
	  --suite test --baseline $(TEST_TIMES_BASELINE) --out $(TEST_TIMES_TABLE); \
	if [ -n "$$failed" ]; then echo "FAIL: test $$failed"; exit 1; fi; \
	echo "PASS: test $$n checks"
