Z80_DB := $(wildcard db/z80/*)
Z80_TOOLS := $(RUST_Z80_TRANSLATE)
Z80_GEN := $(BUILD)/gen/z80/z80_driver.c

$(Z80_GEN): $(ROM) $(Z80_DB) $(Z80_TOOLS)
	@mkdir -p $(dir $@) $(BUILD)/z80
	$(RUST_Z80_TRANSLATE) --rom $(ROM) --db db/z80 \
	  --out $(BUILD)/z80 --gen $(BUILD)/gen/z80

.PHONY: check-z80
check-z80: $(ROM)
	@python3 tests/z80/check.py
