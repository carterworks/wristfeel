SOUND_TOOLS := tools/sound
SOUND_CHECK := tests/sound_tools/check_sound_tools.py

.PHONY: check-sound-tools sound-list

check-sound-tools: rom-check $(SOUND_CHECK) $(SOUND_TOOLS)/sound_data.py \
    $(SOUND_TOOLS)/list_songs.py
	@python3 $(SOUND_CHECK) --rom $(ROM)

sound-list: rom-check $(SOUND_TOOLS)/list_songs.py
	@mkdir -p $(BUILD)/sound
	@python3 $(SOUND_TOOLS)/list_songs.py --rom $(ROM) \
	  > $(BUILD)/sound/list_songs.txt
	@echo "wrote $(BUILD)/sound/list_songs.txt"
