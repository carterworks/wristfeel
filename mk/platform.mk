TEST_CORE := $(BUILD)/tests/test_core
PLATFORM_HDRS := $(wildcard src/platform/*.h)

$(TEST_CORE): tests/platform/test_core.c src/platform/m68k_rt.c src/platform/bus.c $(PLATFORM_HDRS)
	@mkdir -p $(BUILD)/tests
	$(CC) -O1 -g -Wall -Wextra -Isrc/platform -o $@ tests/platform/test_core.c src/platform/m68k_rt.c src/platform/bus.c

.PHONY: check-platform-core
check-platform-core: $(TEST_CORE)
	@$(TEST_CORE)
