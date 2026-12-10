SEED ?= 20261209

.PHONY: check-hand-helpers hand-accept hand-accept-batch hand-verify check-hand

check-hand-helpers:
	@python3 tests/hand/check.py --seed $(SEED)

# STATES goes to the leaf verifier. hand-accept takes only a hidden seed
# (VERIFY_SEED_FILE in the environment); hand-verify also takes VERIFY_SEED
# or SEED on the command line.
hand-accept: $(ROM)
	@test -n "$(FN)" || { echo "FAIL: hand-accept needs FN=<ADDR>"; exit 1; }
	@python3 tools/hand_accept.py accept $(FN) $(if $(STATES),--states $(STATES)) \
	  $(VERIFY_SEED_ARG)

# LIST=<file of addresses or candidate directories> and/or FNS="..."; STATES
# per seed (default 200000); DEST=<dir> accepts into a scratch directory and
# its own replacements.txt instead of src/game/hand/.
hand-accept-batch: $(ROM)
	@python3 tools/hand_accept.py batch $(if $(LIST),--list "$(LIST)") \
	  $(if $(FNS),--fns "$(FNS)") $(if $(STATES),--states $(STATES)) \
	  $(if $(DEST),--dest "$(DEST)") $(VERIFY_SEED_ARG)

hand-verify: $(ROM)
	@test -n "$(FN)" || { echo "FAIL: hand-verify needs FN=<ADDR>"; exit 1; }
	@python3 tools/hand_accept.py verify $(FN) $(if $(STATES),--states $(STATES)) \
	  $(VERIFY_SEED_ARG)

# The deferral set is always the game's own: DEFER on the command line would
# rebuild ristar-trace-defer for another set, which check_hand.py refuses.
check-hand: build $(RIG) $(BUILD)/oracle/musashi_cycles.bin
	@python3 tests/verify/check_hand.py $(if $(MOVIES),--movies "$(MOVIES)")
