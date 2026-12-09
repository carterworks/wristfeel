OBJECTS_DIR := $(BUILD)/assets/objects
OBJECTS_SCRIPTS := tools/assets/objects.py tools/assets/decompress.py \
  tools/assets/png.py tools/assets/tiles.py

$(OBJECTS_DIR)/index.json: $(OBJECTS_SCRIPTS) $(ROM)
	@mkdir -p $(OBJECTS_DIR)
	python3 tools/assets/objects.py --rom $(ROM) --out $(OBJECTS_DIR)

.PHONY: assets-objects check-assets-objects

assets-objects: $(OBJECTS_DIR)/index.json

check-assets-objects: assets-objects tests/assets_objects/check_objects.py \
  tests/assets_objects/expected.json
	@python3 tests/assets_objects/check_objects.py --rom $(ROM) \
	  --objects $(OBJECTS_DIR) --expected tests/assets_objects/expected.json
