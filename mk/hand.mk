SEED ?= 20261209

.PHONY: check-hand-helpers

check-hand-helpers:
	@python3 tests/hand/check.py --seed $(SEED)
