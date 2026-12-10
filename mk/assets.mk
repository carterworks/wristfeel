ASSETS_DIR := $(BUILD)/assets
ASSETS_RUNNER := $(ASSETS_DIR)/bin/decompressor_runner
ASSETS_SCRIPTS := tools/assets/decompress.py tools/assets/list_assets.py

ASSETS_STUBS := $(ASSETS_DIR)/bin/hand_stubs.c

# As for the level runner, the translator decides which gen_NNN.c files define
# what the runner calls, so they are looked up after translation.
$(ASSETS_RUNNER): tests/assets/decompressor_runner.c tests/assets_levels/gen_sources.py \
    $(BUILD)/gen/.translate-stamp $(wildcard $(BUILD)/gen/gen_[0-9]*.c) \
    $(BUILD)/gen/gen.h $(wildcard src/platform/*.h)
	@mkdir -p $(dir $@)
	@sources=$$(python3 tests/assets_levels/gen_sources.py --gen $(BUILD)/gen \
	  --runner tests/assets/decompressor_runner.c --stubs $(ASSETS_STUBS)) || \
	  { echo "$$sources"; echo "FAIL: check-assets no decompressor runner sources"; exit 1; }; \
	echo "decompressor runner links $$sources"; \
	$(CC) -O1 -g -ffunction-sections -fdata-sections -Isrc/platform \
	  -I$(BUILD)/gen -o $@ tests/assets/decompressor_runner.c \
	  $(ASSETS_STUBS) $$sources -Wl,--gc-sections

.PHONY: assets check-assets

assets: $(ASSETS_RUNNER) $(ASSETS_SCRIPTS) $(ROM)
	python3 tools/assets/list_assets.py --rom $(ROM)

check-assets: $(ASSETS_RUNNER) $(ASSETS_SCRIPTS) tests/assets/check_assets.py $(ROM)
	@python3 tests/assets/check_assets.py --rom $(ROM) --runner $(ASSETS_RUNNER) \
	  --work $(ASSETS_DIR)/check
