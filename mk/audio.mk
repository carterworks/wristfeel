AUDIO_DIR := $(BUILD)/work/audio
AUDIO_CFLAGS := -O2 -g -std=c11 -Wall -Wextra -Werror -Isrc/platform
AUDIO_TEST := $(AUDIO_DIR)/test_audio

$(AUDIO_DIR)/psg.o: src/platform/psg.c src/platform/psg.h
	@mkdir -p $(AUDIO_DIR)
	$(CC) $(AUDIO_CFLAGS) -c $< -o $@

$(AUDIO_DIR)/audio.o: src/platform/audio.c src/platform/audio.h
	@mkdir -p $(AUDIO_DIR)
	$(CC) $(AUDIO_CFLAGS) -c $< -o $@

$(AUDIO_DIR)/test_audio.o: tests/audio/test_audio.c src/platform/audio.h src/platform/psg.h
	@mkdir -p $(AUDIO_DIR)
	$(CC) $(AUDIO_CFLAGS) -pthread -c $< -o $@

$(AUDIO_TEST): $(AUDIO_DIR)/test_audio.o $(AUDIO_DIR)/psg.o $(AUDIO_DIR)/audio.o
	$(CC) -o $@ $^ -pthread -lm

.PHONY: check-audio
check-audio: $(AUDIO_TEST)
	@$(AUDIO_TEST)
