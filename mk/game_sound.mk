GAME_SOUND_WORK := $(BUILD)/game-sound
GAME_SOUND_COMPARE := $(GAME_SOUND_WORK)/compare_sound
GAME_SOUND_MOVIES ?= level1 idle sound_test
GAME_SOUND_LOCK := $(if $(RISTAR_HEAVY_LOCK_HELD),,flock $(CURDIR))

$(GAME_SOUND_COMPARE): tests/game_sound/compare_sound.c
	@mkdir -p $(dir $@)
	$(CC) -O2 -g -std=c11 -Wall -Wextra -Werror -o $@ $< -lm

.PHONY: check-game-sound
check-game-sound: $(ROM) $(HEADLESS_BIN) $(GAME_SOUND_COMPARE) \
    $(foreach movie,$(GAME_SOUND_MOVIES),$(BUILD)/ref-sound/$(movie)/capture.stamp)
	@$(GAME_SOUND_LOCK) bash tests/game_sound/check.sh "$(HEADLESS_BIN)" "$(GAME_SOUND_COMPARE)" \
	  "$(ROM)" "$(BUILD)/ref-sound" "$(GAME_SOUND_WORK)" "$(BUILD)/sound" $(GAME_SOUND_MOVIES)

SDL_AUDIO_PROBE_BIN := $(GAME_SOUND_WORK)/ristar-sdl-audio
# MINUTES=N runs N minutes of game frames instead of one (./dev test).  level1
# survives that long with the pad idle past the movie's end; round1_long, idle
# and attract stop at the UNKNOWN TARGET 03469C trap after 20000-33000 frames.
SDL_AUDIO_FRAMES ?= $(if $(MINUTES),$(shell echo $$(($(MINUTES) * 3600))),3600)
SDL_AUDIO_MOVIE ?= level1

$(SDL_AUDIO_PROBE_BIN): $(SDL_OBJS) tests/game_sound/sdl_audio_probe.c $(GAME_HDRS)
	@mkdir -p $(dir $@)
	$(CC) -O1 -g -Wall -Wextra -Werror -Isrc/platform -I$(BUILD)/gen $(SDL2_CFLAGS) -o $@ \
	  tests/game_sound/sdl_audio_probe.c $(SDL_OBJS) $(SDL2_LIBS) -lm \
	  -Wl,--wrap=SDL_QueueAudio -Wl,--wrap=plat_audio_submit -Wl,--wrap=plat_pace_frame

.PHONY: check-sdl-audio
check-sdl-audio: $(ROM) $(SDL_AUDIO_PROBE_BIN) $(SDL_BIN)
	@python3 tools/slot_pool.py exclusive check-sdl-audio -- \
	  bash tests/game_sound/check_sdl_audio.sh "$(SDL_AUDIO_PROBE_BIN)" "$(SDL_BIN)" "$(ROM)" movies/$(SDL_AUDIO_MOVIE).txt \
	  "$(SDL_AUDIO_FRAMES)" "$(GAME_SOUND_WORK)"

.PHONY: probe-sdl-audio-timing check-sdl-audio-split
probe-sdl-audio-timing: $(ROM) $(SDL_AUDIO_PROBE_BIN) $(SDL_BIN)
	@STRICT="$(STRICT)" bash tests/game_sound/probe_sdl_audio_timing.sh "$(SDL_AUDIO_PROBE_BIN)" "$(SDL_BIN)" "$(ROM)" \
	  movies/$(SDL_AUDIO_MOVIE).txt "$(SDL_AUDIO_FRAMES)" "$(GAME_SOUND_WORK)"

check-sdl-audio-split: $(ROM) $(SDL_AUDIO_PROBE_BIN) $(SDL_BIN)
	@bash tests/game_sound/sdl_audio_split_selftest.sh
