CALLGRAPH_RAMCODE := $(BUILD)/gen/ramcode_ff9000.bin
CALLGRAPH_COVERAGE := $(foreach dir,$(wildcard $(BUILD)/ref/idle $(BUILD)/ref/level1),--coverage $(dir))
CALLGRAPH_IMPL := tools/callgraph.py $(wildcard tools/m68k/*.py)
CALLGRAPH_DB := db/entries.txt db/indirect.txt db/indirect_sites.txt db/names.json \
  db/subsystems.txt $(wildcard db/names/*.txt)
CALLGRAPH_ARGS := --rom $(ROM) --db db \
  --segment FF9000:$(CALLGRAPH_RAMCODE):ff9000 \
  $(CALLGRAPH_COVERAGE) --subsystems db/subsystems.txt \
  --out $(BUILD)/analysis/callgraph.json --txt $(BUILD)/analysis/callgraph.txt

.PHONY: callgraph table-target check-callgraph-tables

callgraph: $(ROM) $(CALLGRAPH_RAMCODE) $(CALLGRAPH_IMPL) $(CALLGRAPH_DB)
	@mkdir -p $(BUILD)/analysis
	python3 tools/callgraph.py $(CALLGRAPH_ARGS)

$(BUILD)/analysis/callgraph.json $(BUILD)/analysis/callgraph.txt &: $(ROM) $(CALLGRAPH_RAMCODE) $(CALLGRAPH_IMPL) $(CALLGRAPH_DB)
	@mkdir -p $(BUILD)/analysis
	python3 tools/callgraph.py $(CALLGRAPH_ARGS)

table-target: $(BUILD)/analysis/callgraph.json
	@test -n "$(FN)" || (echo "usage: ./dev table-target FN=XXXXXX"; exit 2)
	@python3 tools/callgraph.py --rom $(ROM) --db db \
	  --out $(BUILD)/analysis/callgraph.json --table-target $(FN)

check-callgraph-tables: $(BUILD)/analysis/callgraph.json $(BUILD)/analysis/callgraph.txt
	@python3 tests/callgraph/test_callgraph_tables.py
	@python3 tools/callgraph.py --rom $(ROM) --db db \
	  --segment FF9000:$(CALLGRAPH_RAMCODE):ff9000 \
	  --out $(BUILD)/analysis/callgraph.json \
	  --txt $(BUILD)/analysis/callgraph.txt --check-tables
