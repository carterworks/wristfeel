PLAY_LAUNCHER ?= $(CURDIR)/play
NO_CORE_DUMP_LIB := $(BUILD)/tests/no_core_dump.so

$(NO_CORE_DUMP_LIB): tests/sdl/no_core_dump.c
	@mkdir -p $(dir $@)
	$(CC) -O2 -Wall -Wextra -Werror -shared -fPIC -o $@ $<

.PHONY: check-play check-play-timeline-control check-play-timeline-control-game-start check-play-timeline-control-dev-shell
check-play: $(NO_CORE_DUMP_LIB)
	@python3 tools/slot_pool.py exclusive check-play -- bash tests/play/check_play.sh "$(PLAY_LAUNCHER)" "$(RISTAR_WESTON)" "$(CURDIR)/$(BUILD)/play-check" "$(CURDIR)/$(NO_CORE_DUMP_LIB)"

check-play-timeline-control: $(NO_CORE_DUMP_LIB)
	@python3 tools/slot_pool.py exclusive check-play-timeline-control -- bash tests/play/check_play_timeline_control.sh "$(PLAY_LAUNCHER)" "$(RISTAR_WESTON)" "$(CURDIR)" "$(CURDIR)/$(NO_CORE_DUMP_LIB)"

check-play-timeline-control-game-start: $(NO_CORE_DUMP_LIB)
	@python3 tools/slot_pool.py exclusive check-play-timeline-control-game-start -- bash tests/play/check_play_timeline_control.sh "$(PLAY_LAUNCHER)" "$(RISTAR_WESTON)" "$(CURDIR)" "$(CURDIR)/$(NO_CORE_DUMP_LIB)" game-start

check-play-timeline-control-dev-shell: $(NO_CORE_DUMP_LIB)
	@python3 tools/slot_pool.py exclusive check-play-timeline-control-dev-shell -- bash tests/play/check_play_timeline_control.sh "$(PLAY_LAUNCHER)" "$(RISTAR_WESTON)" "$(CURDIR)" "$(CURDIR)/$(NO_CORE_DUMP_LIB)" dev-shell
