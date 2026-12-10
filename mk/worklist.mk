WORKLIST_SEGMENT := FF9000:$(TRANSLATE_RAMCODE):ff9000
WORKLIST_COVERAGE := $(foreach dir,$(wildcard $(BUILD)/ref/idle $(BUILD)/ref/level1),--coverage $(dir))
WORKLIST_ARGS := --rom $(ROM) --db db --segment $(WORKLIST_SEGMENT) \
  --replacements src/game/replacements.txt --claims db/claims.txt \
  --functions $(BUILD)/gen/functions.json $(WORKLIST_COVERAGE)

.PHONY: check-worklist worklist-summary worklist-next

check-worklist:
	python3 tools/worklist.py --self-test

worklist-summary: $(ROM) $(TRANSLATE_RAMCODE)
	python3 tools/worklist.py summary $(WORKLIST_ARGS)

worklist-next: $(ROM) $(TRANSLATE_RAMCODE)
	python3 tools/worklist.py next $(WORKLIST_ARGS)
