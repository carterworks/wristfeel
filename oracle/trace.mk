MOVIE ?= idle
FRAMES ?= 600
TRACE_DIR := $(BUILD)/trace/$(MOVIE)
TRACE_GAME := $(BUILD)/ristar-trace

.PHONY: trace-compare
trace-compare: $(RIG) $(BUILD)/oracle/musashi_cycles.bin
	@if [ ! -x $(TRACE_GAME) ]; then \
	  echo "FAIL: trace-compare build/ristar-trace missing - run ./dev build"; \
	  exit 1; \
	fi
	@mkdir -p $(TRACE_DIR)
	python3 tools/trace_compare.py \
	  --a "$(RIG) --cycles $(BUILD)/oracle/musashi_cycles.bin --rom $(ROM) --movie movies/$(MOVIE).txt --frames $(FRAMES) --out $(TRACE_DIR)/rig" \
	  --b "$(TRACE_GAME) --rom $(ROM) --movie movies/$(MOVIE).txt --frames $(FRAMES) --out $(TRACE_DIR)/game" \
	  --work $(TRACE_DIR)
