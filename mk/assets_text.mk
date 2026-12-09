TEXT_DIR := $(BUILD)/assets/text

TEXT_SCRIPTS := tools/assets/text.py tools/assets/decompress.py \
  tools/assets/tiles.py tools/assets/png.py

$(TEXT_DIR)/strings.txt: $(TEXT_SCRIPTS) $(ROM)
	@mkdir -p $(TEXT_DIR)
	python3 tools/assets/text.py --rom $(ROM) --out $(TEXT_DIR)

.PHONY: assets-text check-assets-text

assets-text: $(TEXT_DIR)/strings.txt

check-assets-text: assets-text tests/assets_text/check_assets_text.py
	@python3 tests/assets_text/check_assets_text.py --rom $(ROM) \
	  --movies movies --binary $(BUILD)/ristar-headless \
	  --binary-copy $(TEXT_DIR)/bin/ristar-headless \
	  --work $(TEXT_DIR)/check --out $(TEXT_DIR)
