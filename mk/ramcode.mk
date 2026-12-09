RAMCODE_LIST := db/ramcode.txt
RAMCODE_TOOL := tools/ramcode.py

$(BUILD)/gen/ramcode_%.bin: $(ROM) $(RAMCODE_LIST) $(RAMCODE_TOOL)
	@mkdir -p $(dir $@)
	python3 $(RAMCODE_TOOL) --rom $(ROM) --list $(RAMCODE_LIST) --out-dir $(BUILD)/gen

.PHONY: check-ramcode
check-ramcode: $(BUILD)/gen/ramcode_ff9000.bin $(BUILD)/oracle/refemu movies/level1.txt
	@rm -rf $(BUILD)/ref/ramexec
	@mkdir -p $(BUILD)/ref/ramexec
	@if ! $(BUILD)/oracle/refemu --rom $(ROM) --out $(BUILD)/ref/ramexec \
	      --movie movies/level1.txt --frames 1800 --ram-exec-dir $(BUILD)/ref/ramexec/ramexec; then \
	  echo "FAIL: check-ramcode reference emulator failed"; exit 1; fi
	@dumps=$$(ls $(BUILD)/ref/ramexec/ramexec/ram_*_ff9000.bin 2>/dev/null || true); \
	if [ -z "$$dumps" ]; then \
	  echo "FAIL: check-ramcode no FF9000 dump in $(BUILD)/ref/ramexec/ramexec"; exit 1; fi; \
	if [ $$(printf '%s\n' "$$dumps" | wc -l) -ne 1 ]; then \
	  echo "FAIL: check-ramcode more than one FF9000 dump"; exit 1; fi; \
	if ! out=$$(python3 $(RAMCODE_TOOL) --rom $(ROM) --list $(RAMCODE_LIST) \
	      --name ff9000 --check-against "$$dumps"); then \
	  printf '%s\n' "$$out"; echo "FAIL: check-ramcode reference does not match"; exit 1; fi; \
	printf '%s\n' "$$out"; \
	if printf '%s\n' "$$out" | grep -q 'equal=yes'; then \
	  size=$$(awk '$$4 == "ff9000" { print $$3 }' $(RAMCODE_LIST)); \
	  echo "PASS: check-ramcode size=$$size"; \
	else \
	  echo "FAIL: check-ramcode bytes differ"; exit 1; \
	fi

RAM_TRAMPOLINE_TEST := $(BUILD)/tests/test_ram_trampoline

$(RAM_TRAMPOLINE_TEST): tests/game/test_ram_trampoline.c src/game/ram_trampoline.c \
    src/platform/m68k_rt.c src/platform/bus.c $(wildcard src/platform/*.h)
	@mkdir -p $(BUILD)/tests
	$(CC) -O1 -g -Wall -Wextra -Isrc/platform -o $@ \
	  tests/game/test_ram_trampoline.c src/game/ram_trampoline.c \
	  src/platform/m68k_rt.c src/platform/bus.c

.PHONY: check-ram-trampoline
check-ram-trampoline: $(RAM_TRAMPOLINE_TEST)
	@$(RAM_TRAMPOLINE_TEST)
