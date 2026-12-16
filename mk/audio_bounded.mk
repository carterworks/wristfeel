.SECONDEXPANSION:

AUDIO_BOUNDED_DIR := $(BUILD)/tests/audio_bounded
AUDIO_BOUNDED_WRAP_OBJ := $(AUDIO_BOUNDED_DIR)/audio_wrap.o
AUDIO_BOUNDED_WRAP := $(AUDIO_BOUNDED_DIR)/ristar-audio-wrap
AUDIO_BOUNDED_SCRIPT := $(AUDIO_BOUNDED_DIR)/ristar-audio-script
AUDIO_BOUNDED_WORK := $(BUILD)/work/audio-probe/check
AUDIO_BOUNDED_LINK_WRAPS := -Wl,--wrap=SDL_InitSubSystem -Wl,--wrap=SDL_OpenAudioDevice \
  -Wl,--wrap=SDL_CloseAudioDevice -Wl,--wrap=SDL_PauseAudioDevice \
  -Wl,--wrap=SDL_QueueAudio -Wl,--wrap=SDL_GetQueuedAudioSize
AUDIO_BOUNDED_WRAP_BIN ?= $(AUDIO_BOUNDED_WRAP)
AUDIO_BOUNDED_SCRIPT_BIN ?= $(AUDIO_BOUNDED_SCRIPT)
AUDIO_BOUNDED_GAME_BIN ?= $(SDL_BIN)

$(AUDIO_BOUNDED_WRAP_OBJ): tests/audio_bounded/audio_wrap.c $$(GAME_HDRS)
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) $(SDL2_CFLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

$(AUDIO_BOUNDED_WRAP): $$(SDL_OBJS) $(AUDIO_BOUNDED_WRAP_OBJ)
	$(CC) -g $^ $(SDL2_LIBS) -lm $(AUDIO_BOUNDED_LINK_WRAPS) -o $@

$(AUDIO_BOUNDED_SCRIPT): $$(SDL_OBJS) $(AUDIO_BOUNDED_WRAP_OBJ) $$(SDL_INPUT_SCRIPT_OBJ)
	$(CC) -g $^ $(SDL2_LIBS) -lm $(AUDIO_BOUNDED_LINK_WRAPS) -Wl,--wrap=SDL_PollEvent -o $@

.PHONY: check-audio-bounded
check-audio-bounded: $(AUDIO_BOUNDED_WRAP) $(AUDIO_BOUNDED_SCRIPT) $$(SDL_BIN) $$(ROM) $(BUILD)/tests/no_core_dump.so
	@mkdir -p $(AUDIO_BOUNDED_WORK)
	@tests/sdl/without_devices.sh bash tests/audio_bounded/check_audio_bounded.sh \
	  "$(AUDIO_BOUNDED_WRAP_BIN)" "$(AUDIO_BOUNDED_SCRIPT_BIN)" "$(AUDIO_BOUNDED_GAME_BIN)" \
	  "$(ROM)" "$(AUDIO_BOUNDED_WORK)" "$(BUILD)/tests/no_core_dump.so"

-include $(AUDIO_BOUNDED_WRAP_OBJ:.o=.d)
