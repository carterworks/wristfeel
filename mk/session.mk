SESSION_PACED_BIN := $(BUILD)/ristar-sdl-session
SESSION_WORK := $(BUILD)/session-check
SESSION_MOVIE ?= movies/level1.txt
SESSION_LONG_FRAMES ?= 3600
SESSION_PACED_FRAMES ?= 900

SESSION_GAME_SLEEP_OBJ := $(BUILD)/tests/session_game_sleep.o

$(SESSION_GAME_SLEEP_OBJ): tests/session/game_sleep.c $(GAME_HDRS)
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

# The paced binary wraps only SDL_PollEvent (the injected inputs) and
# sound_frame_end (a sleep on request, nothing otherwise): frame pacing and the
# audio queue are the shipped ones, so a session replay that matches shows that
# neither leaks into game state.
$(SESSION_PACED_BIN): $(SDL_OBJS) $(SDL_INPUT_SCRIPT_OBJ) $(SESSION_GAME_SLEEP_OBJ)
	$(CC) -g $^ $(SDL2_LIBS) -lm -Wl,--wrap=SDL_PollEvent -Wl,--wrap=sound_frame_end -o $@

SESSION_DEPS := $(ROM) $(HEADLESS_BIN) $(SDL_INPUT_BIN) $(SESSION_PACED_BIN) $(NO_CORE_DUMP_LIB)

.PHONY: check-session check-session-playback check-session-pacing check-session-exit check-session-signals
check-session: $(SESSION_DEPS)
	@python3 tools/slot_pool.py exclusive check-session -- tests/sdl/without_devices.sh bash tests/session/check_session.sh "$(HEADLESS_BIN)" "$(SDL_INPUT_BIN)" "$(SESSION_PACED_BIN)" \
	  "$(ROM)" "$(SESSION_MOVIE)" "$(SESSION_WORK)" "$(SESSION_LONG_FRAMES)" "$(SESSION_PACED_FRAMES)" "$(NO_CORE_DUMP_LIB)" all

check-session-playback: $(SESSION_DEPS)
	@python3 tools/slot_pool.py exclusive check-session-playback -- tests/sdl/without_devices.sh bash tests/session/check_session.sh "$(HEADLESS_BIN)" "$(SDL_INPUT_BIN)" "$(SESSION_PACED_BIN)" \
	  "$(ROM)" "$(SESSION_MOVIE)" "$(SESSION_WORK)/playback" "$(SESSION_LONG_FRAMES)" "$(SESSION_PACED_FRAMES)" "$(NO_CORE_DUMP_LIB)" playback

check-session-pacing: $(SESSION_DEPS)
	@python3 tools/slot_pool.py exclusive check-session-pacing -- tests/sdl/without_devices.sh bash tests/session/check_session.sh "$(HEADLESS_BIN)" "$(SDL_INPUT_BIN)" "$(SESSION_PACED_BIN)" \
	  "$(ROM)" "$(SESSION_MOVIE)" "$(SESSION_WORK)/pacing" "$(SESSION_LONG_FRAMES)" "$(SESSION_PACED_FRAMES)" "$(NO_CORE_DUMP_LIB)" pacing

check-session-exit: $(SESSION_DEPS)
	@python3 tools/slot_pool.py exclusive check-session-exit -- tests/sdl/without_devices.sh bash tests/session/check_session.sh "$(HEADLESS_BIN)" "$(SDL_INPUT_BIN)" "$(SESSION_PACED_BIN)" \
	  "$(ROM)" "$(SESSION_MOVIE)" "$(SESSION_WORK)/exit" "$(SESSION_LONG_FRAMES)" "$(SESSION_PACED_FRAMES)" "$(NO_CORE_DUMP_LIB)" exit

check-session-signals: $(SESSION_DEPS)
	@python3 tools/slot_pool.py exclusive check-session-signals -- tests/sdl/without_devices.sh bash tests/session/check_session.sh "$(HEADLESS_BIN)" "$(SDL_INPUT_BIN)" "$(SESSION_PACED_BIN)" \
	  "$(ROM)" "$(SESSION_MOVIE)" "$(SESSION_WORK)/signals" "$(SESSION_LONG_FRAMES)" "$(SESSION_PACED_FRAMES)" "$(NO_CORE_DUMP_LIB)" signals
