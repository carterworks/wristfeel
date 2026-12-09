MOVIE ?= idle
FRAMES ?= 600
TRACE_CYCLES ?=
DEFER ?=
TRACE_EXTRA := $(if $(filter 1,$(TRACE_CYCLES)),--trace-cycles)
TRACE_DEFER := $(if $(DEFER),--defer $(DEFER))
TRACE_DIR := $(BUILD)/trace/$(MOVIE)$(if $(DEFER),-defer,)
TRACE_GAME := $(if $(DEFER),$(BUILD)/ristar-trace-defer,$(BUILD)/ristar-trace)

.PHONY: trace-compare
trace-compare: $(RIG) $(BUILD)/oracle/musashi_cycles.bin
	@if [ ! -x $(TRACE_GAME) ]; then \
	  echo "FAIL: trace-compare $(TRACE_GAME) missing - run ./dev build"; \
	  exit 1; \
	fi
	@mkdir -p $(TRACE_DIR)
	python3 tools/trace_compare.py $(TRACE_EXTRA) \
	  --a "$(RIG) --cycles $(BUILD)/oracle/musashi_cycles.bin --rom $(ROM) --movie movies/$(MOVIE).txt --frames $(FRAMES) --out $(TRACE_DIR)/rig $(TRACE_EXTRA) $(TRACE_DEFER)" \
	  --b "$(TRACE_GAME) --rom $(ROM) --movie movies/$(MOVIE).txt --frames $(FRAMES) --out $(TRACE_DIR)/game $(TRACE_EXTRA)" \
	  --work $(TRACE_DIR)

.PHONY: check-trace-compare
check-trace-compare:
	@if python3 tools/trace_compare.py --self-test; then \
	  echo "PASS: check-trace-compare"; \
	else \
	  echo "FAIL: check-trace-compare"; \
	  exit 1; \
	fi
