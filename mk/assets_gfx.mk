ASSETS_GFX := $(BUILD)/assets
ASSETS_GFX_SCRIPTS := tools/assets/palettes.py tools/assets/tiles.py tools/assets/png.py

$(ASSETS_GFX)/palettes/index.json: $(ASSETS_GFX_SCRIPTS) $(ROM)
	@mkdir -p $(ASSETS_GFX)/palettes
	python3 tools/assets/palettes.py --rom $(ROM) --out $(ASSETS_GFX)/palettes

$(ASSETS_GFX)/tiles/manifest.json: $(ASSETS_GFX_SCRIPTS) $(ROM)
	@mkdir -p $(ASSETS_GFX)/tiles
	python3 tools/assets/tiles.py --rom $(ROM) --out $(ASSETS_GFX)/tiles

.PHONY: assets-gfx check-assets-gfx

assets-gfx: $(ASSETS_GFX)/palettes/index.json $(ASSETS_GFX)/tiles/manifest.json

check-assets-gfx: assets-gfx tests/assets_gfx/check_assets_gfx.py
	@python3 tests/assets_gfx/check_assets_gfx.py --rom $(ROM) --movies movies \
	  --binary $(BUILD)/ristar-headless \
	  --binary-copy $(ASSETS_GFX)/bin2/ristar-headless \
	  --work $(ASSETS_GFX)/check-gfx \
	  --palettes $(ASSETS_GFX)/palettes --tiles $(ASSETS_GFX)/tiles
