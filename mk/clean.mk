# build/ is disposable: what must survive a clean lives under local/ (the owner's
# sessions and evidence, workers' deliveries), which no target touches.  Inside
# build/ there are three kinds of entry, and each target removes one kind only:
#  1. products, compiled and generated from tracked files: `./dev clean` removes
#     exactly the list below, never build/ as a whole;
#  2. derived caches, expensive and keyed or stamped on their inputs (reference
#     captures, the capture cache, coverage, snapshots): only `./dev clean-cache`;
#  3. kept by every target: build/work/ (deliveries and progress files from before
#     local/ existed), build/sessions/ and build/sound/ (the owner's recordings until
#     they move to local/), build/movies/bin/ (frozen binaries no target rebuilds).
# An entry in no list is kept and named by `clean`, so a new product is added here
# rather than deleted by a wildcard.
CLEAN_PRODUCTS := analysis assets build-id.txt cargo check-game-objects-selftest check-hand check-ref-pictures check-ref-pictures-corpus \
  check-rig-defer check-translate check-verify-leaf defer game-obj game-obj-trace game-sound gen hand liveness \
  movies/long movies/runs names names.lock nohand oracle pictures play-check rig rig-defer \
  ristar ristar-headless ristar-trace ristar-trace-defer ristar-trace-defer.set \
  ristar.objs ristar-headless.objs ristar-trace.objs ristar-trace-defer.objs \
  ristar-sdl-buttons ristar-sdl-controller ristar-sdl-input ristar-sdl-session run \
  session-check test-logs test-stamps test-times tests trace trap-report-check trap_report verify web web-obj web-run \
  ym_vectors z80 z80difftest
CLEAN_PRODUCT_PATTERNS := decomp decomp-* gen-decomp* ristar-decomp*
CLEAN_CACHES := cache ref ref-sound movies/coverage snapshots
CLEAN_KEPT := work sessions sound movies/bin .locks .slots

CLEAN_KNOWN_TOP := $(sort $(foreach p,$(CLEAN_PRODUCTS) $(CLEAN_CACHES) $(CLEAN_KEPT),$(firstword $(subst /, ,$(p)))))

.PHONY: clean clean-cache

clean:
	@cd $(BUILD) 2>/dev/null || exit 0; \
	rm -rf -- $(CLEAN_PRODUCTS) $(CLEAN_PRODUCT_PATTERNS); \
	for entry in * .[!.]*; do \
	  [ -e "$$entry" ] || continue; \
	  case " $(CLEAN_KNOWN_TOP) " in *" $$entry "*) continue ;; esac; \
	  case "$$entry" in decomp|decomp-*|gen-decomp*|ristar-decomp*) continue ;; esac; \
	  echo "clean: kept $(BUILD)/$$entry, which no list in mk/clean.mk names"; \
	done

clean-cache:
	@cd $(BUILD) 2>/dev/null || exit 0; rm -rf -- $(CLEAN_CACHES)

.PHONY: check-clean
check-clean:
	@bash tests/infra/check_clean.sh
