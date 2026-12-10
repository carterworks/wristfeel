SEED ?= 20261209

.PHONY: check-hand-helpers hand-accept hand-verify check-hand

check-hand-helpers:
	@python3 tests/hand/check.py --seed $(SEED)

# STATES and VERIFY_SEED (or SEED on the command line) go to the leaf verifier;
# VERIFY_SEED_FILE in the environment gives it a hidden seed.
hand-accept: $(ROM)
	@test -n "$(FN)" || { echo "FAIL: hand-accept needs FN=<ADDR>"; exit 1; }
	@python3 tools/hand_accept.py accept $(FN) $(if $(STATES),--states $(STATES)) \
	  $(VERIFY_SEED_ARG)

hand-verify: $(ROM)
	@test -n "$(FN)" || { echo "FAIL: hand-verify needs FN=<ADDR>"; exit 1; }
	@python3 tools/hand_accept.py verify $(FN) $(if $(STATES),--states $(STATES)) \
	  $(VERIFY_SEED_ARG)

# The deferral set is always the game's own: DEFER on the command line would
# rebuild ristar-trace-defer for another set, which check_hand.py refuses.
check-hand: build $(RIG) $(BUILD)/oracle/musashi_cycles.bin
	@python3 tests/verify/check_hand.py $(if $(MOVIES),--movies "$(MOVIES)")
