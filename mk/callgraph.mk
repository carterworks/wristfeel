CALLGRAPH_RAMCODE := $(BUILD)/gen/ramcode_ff9000.bin
CALLGRAPH_COVERAGE := $(foreach dir,$(wildcard $(BUILD)/ref/idle $(BUILD)/ref/level1),--coverage $(dir))
CALLGRAPH_ARGS := --rom $(ROM) --db db \
  --segment FF9000:$(CALLGRAPH_RAMCODE):ff9000 \
  $(CALLGRAPH_COVERAGE) --subsystems db/subsystems.txt \
  --out $(BUILD)/analysis/callgraph.json --txt $(BUILD)/analysis/callgraph.txt

.PHONY: callgraph

callgraph: $(ROM) $(CALLGRAPH_RAMCODE)
	@mkdir -p $(BUILD)/analysis
	python3 tools/callgraph.py $(CALLGRAPH_ARGS)
