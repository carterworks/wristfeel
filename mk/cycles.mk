CYCLES_BY_OPCODE := $(BUILD)/gen/cycles_by_opcode.bin

$(CYCLES_BY_OPCODE): tools/m68k/cycles.py tools/m68k/decode.py
	@mkdir -p $(dir $@)
	python3 tools/m68k/cycles.py --out $@

.PHONY: check-cycles
check-cycles: $(CYCLES_BY_OPCODE) $(BUILD)/oracle/musashi_cycles.bin
	@out=$$(python3 tools/m68k/cycles.py --check $(BUILD)/oracle/musashi_cycles.bin); \
	printf '%s\n' "$$out"; \
	n=$$(printf '%s\n' "$$out" | sed -n 's/^entries=.* mismatches=\([0-9]*\)$$/\1/p'); \
	if [ "$$n" = "0" ]; then \
	  echo "PASS: check-cycles"; \
	else \
	  echo "FAIL: check-cycles mismatches=$${n:-unknown}"; \
	  exit 1; \
	fi
