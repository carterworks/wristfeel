WORKLIST_SEGMENT := FF9000:$(TRANSLATE_RAMCODE):ff9000
# Every recorded movie's coverage: without it "executed" (and so eligibility)
# reflects two movies only (review 0006 D).
WORKLIST_COVERAGE := $(foreach dir,$(wildcard $(BUILD)/ref/idle $(BUILD)/ref/level1) \
  $(patsubst %/coverage.bin,%,$(wildcard $(BUILD)/movies/coverage/*/coverage.bin)),--coverage $(dir))
WORKLIST_ARGS := --rom $(ROM) --db db --segment $(WORKLIST_SEGMENT) \
  --replacements src/game/replacements.txt --claims db/claims.txt \
  --functions $(BUILD)/gen/functions.json $(WORKLIST_COVERAGE)

.PHONY: check-worklist worklist-summary worklist-next

check-worklist:
	python3 tools/worklist.py --self-test

worklist-summary: $(ROM) $(TRANSLATE_RAMCODE)
	python3 tools/worklist.py summary $(WORKLIST_ARGS)

# MAX_INSNS=<n> and NO_STUBS=1 narrow the list; verify-leaf-eligible TIER=
# filters by every ceiling of the decompile tiers.
worklist-next: $(ROM) $(TRANSLATE_RAMCODE)
	python3 tools/worklist.py next $(WORKLIST_ARGS) \
	  $(if $(MAX_INSNS),--max-insns $(MAX_INSNS)) $(if $(NO_STUBS),--no-stubs)
