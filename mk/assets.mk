ASSETS_DIR := $(BUILD)/assets
ASSETS_RUNNER := $(ASSETS_DIR)/bin/decompressor_runner
ASSETS_SCRIPTS := tools/assets/decompress.py tools/assets/list_assets.py

$(ASSETS_RUNNER): tests/assets/decompressor_runner.c $(BUILD)/gen/gen_000.c \
    $(BUILD)/gen/gen.h $(wildcard src/platform/*.h)
	@mkdir -p $(dir $@)
	$(CC) -O1 -g -ffunction-sections -fdata-sections -Isrc/platform \
	  -I$(BUILD)/gen -o $@ tests/assets/decompressor_runner.c \
	  $(BUILD)/gen/gen_000.c -Wl,--gc-sections

.PHONY: assets check-assets

assets: $(ASSETS_RUNNER) $(ASSETS_SCRIPTS) $(ROM)
	python3 tools/assets/list_assets.py --rom $(ROM)

check-assets: $(ASSETS_RUNNER) $(ASSETS_SCRIPTS) tests/assets/check_assets.py $(ROM)
	@python3 tests/assets/check_assets.py --rom $(ROM) --runner $(ASSETS_RUNNER) \
	  --work $(ASSETS_DIR)/check
