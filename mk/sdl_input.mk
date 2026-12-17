SDL_INPUT_SCRIPT_OBJ := $(BUILD)/tests/sdl_input_script.o
SDL_INPUT_BIN := $(BUILD)/ristar-sdl-input
SDL_INPUT_BUTTONS_BIN := $(BUILD)/ristar-sdl-buttons
SDL_INPUT_CONTROLLER_BIN := $(BUILD)/ristar-sdl-controller
SDL_INPUT_BUTTON_OBJS := $(filter-out $(GAME_OBJDIR)/src/platform/main.o,$(SDL_OBJS))

$(SDL_INPUT_SCRIPT_OBJ): tests/sdl/sdl_input_script.c $(GAME_HDRS)
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) $(SDL2_CFLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

$(SDL_INPUT_BIN): $(SDL_OBJS) $(SDL_INPUT_SCRIPT_OBJ)
	$(CC) -g $^ $(SDL2_LIBS) -lm -Wl,--wrap=SDL_PollEvent -Wl,--wrap=plat_pace_frame -o $@

$(SDL_INPUT_BUTTONS_BIN): $(SDL_INPUT_BUTTON_OBJS) tests/sdl/test_sdl_buttons.c $(GAME_HDRS)
	@mkdir -p $(dir $@)
	$(CC) -O1 -g -Wall -Wextra -Isrc/platform -I$(BUILD)/gen $(SDL2_CFLAGS) -o $@ \
	      tests/sdl/test_sdl_buttons.c $(SDL_INPUT_BUTTON_OBJS) $(SDL2_LIBS) -lm \
	      -Wl,--wrap=plat_pace_frame

$(SDL_INPUT_CONTROLLER_BIN): $(SDL_INPUT_BUTTON_OBJS) tests/sdl/test_sdl_controller.c $(GAME_HDRS)
	@mkdir -p $(dir $@)
	$(CC) -O1 -g -Wall -Wextra -Isrc/platform -I$(BUILD)/gen $(SDL2_CFLAGS) -o $@ \
	      tests/sdl/test_sdl_controller.c $(SDL_INPUT_BUTTON_OBJS) $(SDL2_LIBS) -lm \
	      -Wl,--wrap=plat_pace_frame -Wl,--wrap=SDL_SetWindowFullscreen

.PHONY: check-sdl-input
check-sdl-input: $(SDL_INPUT_BIN) $(SDL_INPUT_BUTTONS_BIN) $(SDL_INPUT_CONTROLLER_BIN) $(HEADLESS_BIN) $(SDL_BIN)
	@SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy python3 tools/slot_pool.py exclusive check-sdl-input -- \
	  tests/sdl/without_devices.sh bash tests/sdl/check.sh "$(HEADLESS_BIN)" "$(SDL_INPUT_BIN)" "$(SDL_INPUT_BUTTONS_BIN)" \
	  "$(ROM)" "movies/level1.txt" "$(BUILD)/run" \
	  "$(if $(SDL_INPUT_FRAMES),$(SDL_INPUT_FRAMES),1400)" \
	  "$(SDL_INPUT_CONTROLLER_BIN)" "$(SDL_BIN)"
