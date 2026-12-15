GAME_SOUND_CONTROL_WORK := $(GAME_SOUND_WORK)/control

.PHONY: check-game-sound-control
check-game-sound-control: $(ROM) $(HEADLESS_BIN) $(GAME_SOUND_COMPARE) \
    $(foreach movie,$(GAME_SOUND_MOVIES),$(BUILD)/ref-sound/$(movie)/capture.stamp)
	@$(GAME_SOUND_LOCK) bash tests/game_sound/check_status_control.sh "$(HEADLESS_BIN)" "$(GAME_SOUND_COMPARE)" \
	  "$(ROM)" "$(BUILD)/ref-sound" "$(GAME_SOUND_CONTROL_WORK)" $(GAME_SOUND_MOVIES)
