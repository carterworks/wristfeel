TEST_SCHED := $(BUILD)/tests/test_sched
SCHED_HDRS := $(wildcard src/platform/*.h)

$(TEST_SCHED): tests/platform/test_sched.c src/platform/sched.c src/platform/io.c src/platform/run.c \
               src/platform/backend_headless.c src/platform/m68k_rt.c src/platform/bus.c $(SCHED_HDRS)
	@mkdir -p $(BUILD)/tests
	$(CC) -O1 -g -Wall -Wextra -Isrc/platform -o $@ tests/platform/test_sched.c src/platform/sched.c \
	      src/platform/io.c src/platform/run.c src/platform/backend_headless.c \
	      src/platform/m68k_rt.c src/platform/bus.c

.PHONY: check-platform-sched
check-platform-sched: $(TEST_SCHED)
	@$(TEST_SCHED)
