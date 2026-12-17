# Timing-lead diagnosis (docs/notes/timing_lead.md): the reference's 68000 clock per
# instruction against the game's, and the lead at the sound driver's busy-byte polls.
# refemu-time (built by oracle/timing_lead.mk) is refemu with -DTIMING_LEAD_TRACE, an
# opt-in per-instruction time trace; the plain refemu binary and its outputs are unchanged.

TL_REF := $(BUILD)/oracle/timing_lead/refemu-time
TL_WORK := $(BUILD)/work/timing-lead
TL_MOVIE ?= level1
TL_FRAMES ?= 416
TL_POLLS ?= 710
TL_ARGS = --ref-bin $(TL_REF) --game-bin $(BUILD)/ristar-trace --rom $(ROM) \
  --movie $(TL_MOVIE) --frames $(TL_FRAMES) --polls $(TL_POLLS) --work $(TL_WORK)/check \
  --expect tests/timing_lead/expected_$(TL_MOVIE).txt

.PHONY: timing-lead-ref check-timing-lead timing-lead-expect
timing-lead-ref: $(TL_REF)

check-timing-lead: $(TL_REF)
	@if [ ! -x $(BUILD)/ristar-trace ]; then \
	  echo "FAIL: check-timing-lead $(BUILD)/ristar-trace missing - run ./dev build"; exit 1; \
	fi
	@python3 tests/timing_lead/check_timing_lead.py $(TL_ARGS)

# Rewrites the expectation from today's measurement; for the timing fix, after review.
timing-lead-expect: $(TL_REF)
	@python3 tests/timing_lead/check_timing_lead.py $(TL_ARGS) --write-expect

# Refresh inside a hand-written function's deferred region is not modelled (notes section 12),
# so the decompiled build stays frame-exact only while its deferral set is empty.
DEFERRED_SET := $(BUILD)/gen-decomp/deferred.txt

.PHONY: check-deferral-empty
check-deferral-empty: $(BUILD)/gen-decomp/.translate-stamp
	@n=$$(wc -l < $(DEFERRED_SET)); \
	if [ "$$n" -ne 0 ]; then \
	  echo "FAIL: check-deferral-empty deferred=$$n file=$(DEFERRED_SET): hand-written functions with deferred addresses cannot ship until the new timing contract exists (docs/notes/timing_lead.md section 12)"; \
	  exit 1; \
	fi; \
	echo "PASS: check-deferral-empty deferred=0 file=$(DEFERRED_SET)"
