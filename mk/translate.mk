TRANSLATE_STAMP := $(BUILD)/gen/.translate-stamp
TRANSLATE_RAMCODE := $(BUILD)/gen/ramcode_ff9000.bin
TRANSLATE_INPUTS = $(ROM) $(filter-out db/claims.txt,$(wildcard db/*)) \
  $(wildcard tools/m68k/*.py) $(wildcard tools/m68k/families/*.py) \
  tools/translate.py src/game/replacements.txt $(TRANSLATE_RAMCODE)

.SECONDEXPANSION:

.PHONY: translate check-translate

# The generated .c files are prerequisites of their own stamp. check-translate
# rewrites them without the segment, so a later build must notice that they
# changed and translate again.
$(TRANSLATE_STAMP): $(TRANSLATE_INPUTS) $$(wildcard $(BUILD)/gen/gen_*.c)
	@mkdir -p $(BUILD)/gen
	python3 tools/translate.py --rom $(ROM) --db db --out $(BUILD)/gen \
	  --segment FF9000:$(TRANSLATE_RAMCODE):ff9000 \
	  --replacements src/game/replacements.txt
	@touch $@

translate: $(TRANSLATE_STAMP)

check-translate: $(ROM)
	@python3 tests/translate/check.py
