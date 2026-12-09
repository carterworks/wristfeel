SOUND_WORK := $(BUILD)/work/sound
SOUND_TEST := $(SOUND_WORK)/check_sound
SOUND_CAPTURES := $(BUILD)/ref-sound
SOUND_SRCS := src/platform/sound.c src/platform/ym2612.c src/platform/psg.c \
  src/platform/audio.c src/platform/z80_rt.c
SOUND_HDRS := src/platform/sound.h src/platform/ym2612.h src/platform/psg.h \
  src/platform/audio.h src/platform/z80.h

# The replays run whole reference captures; a leak there once took the machine
# down.  The check therefore holds the shared heavy lock (unless the caller
# already does) and runs under a hard memory cap and a time limit.
SOUND_MEM_MAX ?= $(or $(RISTAR_MEM_MAX),2G)
SOUND_TIME_LIMIT ?= 1200
SOUND_LOCK := $(if $(RISTAR_HEAVY_LOCK_HELD),,flock $(CURDIR))
SOUND_CAPPED := $(SOUND_LOCK) systemd-run --user --scope -q \
  -p MemoryMax=$(SOUND_MEM_MAX) -p MemorySwapMax=512M -- timeout $(SOUND_TIME_LIMIT)

$(SOUND_TEST): tests/sound/test_sound.c $(SOUND_SRCS) $(SOUND_HDRS) $(Z80_GEN)
	@mkdir -p $(SOUND_WORK)
	$(CC) -O2 -g -std=c11 -D_DEFAULT_SOURCE -Wall -Wextra -Werror -Isrc/platform -pthread \
	  -o $@ tests/sound/test_sound.c $(SOUND_SRCS) $(Z80_GEN) -lm

.PHONY: check-sound
check-sound: $(ROM) $(SOUND_TEST)
	@$(SOUND_CAPPED) $(SOUND_TEST) --rom $(ROM) --captures $(SOUND_CAPTURES) \
	  --wav $(SOUND_WORK)/level1.wav --log $(SOUND_WORK)/level1.log \
	  || { echo "FAIL: check-sound exited with status $$? (memory cap $(SOUND_MEM_MAX), time limit $(SOUND_TIME_LIMIT) s)"; exit 1; }
