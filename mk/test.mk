TEST_CHECKS := check-analysis-unit check-db check-cycles check-decode \
  check-difftest-selftest check-difftest check-platform-core \
  check-hand-helpers \
  check-platform-sched check-platform-vdp-io check-backend-sdl check-play \
  check-vdp-render check-ramcode check-ram-trampoline check-worklist \
  check-game-objects-selftest check-game-objects analyze check-translate check-indirect-surface check-callgraph-tables check-clean-build \
  check-sync-lists check-verify-tree check-verify-leaf check-rig-defer check-hand check-movies \
  check-platform-render check-ref-pictures check-game-sound check-sdl-audio \
  check-sdl-input check-session check-trap-report check-timing-lead check-deferral-empty \
  check-timing-vectors check-timing-lead-rig check-clean

.PHONY: test check-difftest

check-difftest:
	+@$(MAKE) --no-print-directory difftest FAMILY=all CYCLES=1 ACCESS=1 ODD=1 IMASK=1
	@echo "PASS: check-difftest"

test:
	+@python3 tests/infra/measured.py build -- $(MAKE) --no-print-directory build
	@set -e; n=0; \
	for t in $(TEST_CHECKS); do \
	  echo "== $$t"; \
	  if ! python3 tests/infra/measured.py $$t -- $(MAKE) --no-print-directory $$t; then \
	    echo "FAIL: test $$t"; exit 1; \
	  fi; \
	  n=$$((n+1)); \
	done; \
	echo "PASS: test $$n checks"
