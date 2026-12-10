TEST_SCHED := $(BUILD)/tests/test_sched
SCHED_HDRS := $(wildcard src/platform/*.h)
SCHED_SRCS := src/platform/sched.c src/platform/io.c src/platform/run.c \
  src/platform/backend_headless.c src/platform/m68k_rt.c src/platform/bus.c \
  src/platform/sound.c src/platform/ym2612.c src/platform/psg.c src/platform/audio.c \
  src/platform/z80_rt.c $(BUILD)/gen/z80/z80_driver.c

$(TEST_SCHED): tests/platform/test_sched.c $(SCHED_SRCS) $(SCHED_HDRS)
	@mkdir -p $(BUILD)/tests
	$(CC) -O1 -g -Wall -Wextra -Isrc/platform -o $@ tests/platform/test_sched.c $(SCHED_SRCS) -lm

.PHONY: check-platform-sched
check-platform-sched: $(TEST_SCHED)
	@$(TEST_SCHED)
