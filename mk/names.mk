NAMES_SEGMENT = FF9000:$(TRANSLATE_RAMCODE):ff9000
NAMES_ARGS = --rom $(ROM) --db db/names --analysis-db db --segment $(NAMES_SEGMENT) \
  --analysis $(BUILD)/gen/analysis.json --profile $(BUILD)/analysis/ram_access.json

.PHONY: ram-profile names-list names-check check-names

ram-profile: $(ROM) $(BUILD)/gen/ramcode_ff9000.bin tools/ram_profile.py \
    $(wildcard tools/m68k/*.py) db/entries.txt db/indirect.txt
	@mkdir -p $(BUILD)/analysis
	python3 tools/ram_profile.py --rom $(ROM) --db db \
	  --segment $(NAMES_SEGMENT) --out-dir $(BUILD)/analysis

names-list:
	python3 tools/names.py list --db db/names

names-check:
	python3 tools/names.py check $(NAMES_ARGS)

check-names: ram-profile $(ROM) $(BUILD)/gen/ramcode_ff9000.bin
	@python3 tests/names/run_tests.py
	@python3 tools/names.py check $(NAMES_ARGS)
	@mkdir -p $(BUILD)/names
	@python3 tools/names.py export-header --db db/names \
	  --out $(BUILD)/gen/names.h
	@python3 tests/names/check_superset.py tests/names/committed_identifiers.txt \
	  $(BUILD)/gen/names.h
	$(CC) -std=c11 -Wall -Wextra -Werror -Isrc/platform -I$(BUILD)/gen \
	  -c tests/names/header_smoke.c -o $(BUILD)/names/header_smoke.o
	@stats=$$(python3 tools/names.py stats --db db/names) && \
	  echo "PASS: check-names $$stats"
