PLAY_LAUNCHER ?= $(CURDIR)/play

.PHONY: check-play
check-play:
	@bash tests/play/check_play.sh "$(PLAY_LAUNCHER)" "$(RISTAR_WESTON)" "$(CURDIR)/$(BUILD)/play-check"
