ANALYZE_REF_RUNS := $(BUILD)/ref/idle/hashes.txt $(BUILD)/ref/level1/hashes.txt
ANALYZE_RAMCODE := $(BUILD)/gen/ramcode_ff9000.bin

.PHONY: analyze check-analysis-unit

analyze: $(ROM) $(ANALYZE_REF_RUNS) $(ANALYZE_RAMCODE)
	@mkdir -p $(BUILD)/gen
	python3 tools/analyze.py --rom $(ROM) --db db \
	  --segment FF9000:$(ANALYZE_RAMCODE):ff9000 \
	  --out $(BUILD)/gen/analysis.json --report $(BUILD)/gen/analysis_report.txt \
	  --coverage $(BUILD)/ref/idle --coverage $(BUILD)/ref/level1 \
	  --used-ops $(BUILD)/gen/used_ops.txt

check-analysis-unit:
	python3 tools/analyze.py --self-test
