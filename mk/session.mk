SESSION_PACED_BIN := $(BUILD)/ristar-sdl-session
SESSION_WORK := $(BUILD)/session-check
SESSION_MOVIE ?= movies/level1.txt
SESSION_LONG_FRAMES ?= 3600
SESSION_PACED_FRAMES ?= 900

# The paced binary wraps only SDL_PollEvent (the injected inputs): frame pacing
# and the audio queue are the shipped ones, so a session replay that matches
# shows that neither leaks into game state.
$(SESSION_PACED_BIN): $(SDL_OBJS) $(SDL_INPUT_SCRIPT_OBJ)
	$(CC) -g $^ $(SDL2_LIBS) -lm -Wl,--wrap=SDL_PollEvent -o $@

.PHONY: check-session
check-session: $(ROM) $(HEADLESS_BIN) $(SDL_INPUT_BIN) $(SESSION_PACED_BIN) $(NO_CORE_DUMP_LIB)
	@tests/sdl/without_devices.sh bash tests/session/check_session.sh "$(HEADLESS_BIN)" "$(SDL_INPUT_BIN)" "$(SESSION_PACED_BIN)" \
	  "$(ROM)" "$(SESSION_MOVIE)" "$(SESSION_WORK)" "$(SESSION_LONG_FRAMES)" "$(SESSION_PACED_FRAMES)" "$(NO_CORE_DUMP_LIB)"
