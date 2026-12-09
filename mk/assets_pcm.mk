PCM_DIR := $(BUILD)/assets/pcm
PCM_TOOL := tools/assets/pcm.py
PCM_CHECK := tests/assets_pcm/check_assets_pcm.py

.PHONY: assets-pcm check-assets-pcm

assets-pcm: $(ROM) $(PCM_TOOL)
	@python3 $(PCM_TOOL) --rom $(ROM) --out $(PCM_DIR)

check-assets-pcm: $(ROM) $(PCM_TOOL) $(PCM_CHECK)
	@python3 $(PCM_CHECK) --rom $(ROM) --work $(BUILD)/assets/check/pcm
