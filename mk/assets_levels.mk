LEVELS_DIR := $(BUILD)/assets/levels
# Extra function addresses the runner link must find: a nonexistent one
# demonstrates the not-found failure.  Such a runner is built apart, so it
# never stands in for the plain one.
LEVELS_REQUIRE ?=
ifeq ($(strip $(LEVELS_REQUIRE)),)
LEVELS_TEST_DIR := $(BUILD)/assets/levels-test
else
LEVELS_TEST_DIR := $(BUILD)/assets/levels-test-require
endif
LEVELS_RUNNER := $(LEVELS_TEST_DIR)/level_runner
LEVELS_STUBS := $(LEVELS_TEST_DIR)/hand_stubs.c
LEVELS_HDRS := $(wildcard src/platform/*.h) $(BUILD)/gen/gen.h
LEVELS_SCRIPTS := tools/assets/levels.py tools/assets/maps.py \
  tools/assets/decompress.py

# The translator moves functions between gen_NNN.c files, so the files that
# define what the runner calls are looked up at make time, never named here.
$(LEVELS_RUNNER): tests/assets_levels/level_runner.c tests/assets_levels/gen_sources.py \
    $(wildcard $(BUILD)/gen/gen_[0-9]*.c) $(LEVELS_HDRS)
	@mkdir -p $(dir $@)
	@sources=$$(python3 tests/assets_levels/gen_sources.py --gen $(BUILD)/gen \
	  --runner tests/assets_levels/level_runner.c --stubs $(LEVELS_STUBS) \
	  --require "$(LEVELS_REQUIRE)") || { echo "$$sources"; exit 1; }; \
	echo "level runner links $$sources"; \
	$(CC) -O1 -g -ffunction-sections -fdata-sections -Isrc/platform \
	  -I$(BUILD)/gen -o $@ tests/assets_levels/level_runner.c \
	  $(LEVELS_STUBS) $$sources -Wl,--gc-sections

ifneq ($(strip $(LEVELS_REQUIRE)),)
.PHONY: $(LEVELS_RUNNER)
endif

.PHONY: assets-levels check-assets-levels

assets-levels: $(LEVELS_SCRIPTS) $(ROM)
	python3 tools/assets/levels.py --rom $(ROM) --out $(LEVELS_DIR)
	@for n in $$(seq 0 20); do \
	  python3 tools/assets/maps.py --rom $(ROM) --out $(LEVELS_DIR)/maps \
	    --level $$n || exit 1; \
	done
	@python3 tools/assets/maps.py --rom $(ROM) --out $(LEVELS_DIR)/maps \
	  --static-spans
	@for n in $$(seq 0 13); do \
	  python3 tools/assets/maps.py --rom $(ROM) --out $(LEVELS_DIR)/maps \
	    --special $$n || exit 1; \
	done

# build first: the movie part runs the game binary, and the runner links
# whatever translation build leaves in build/gen.
check-assets-levels: build assets-levels $(LEVELS_RUNNER) $(ROM)
	@python3 tests/assets_levels/check_levels.py --rom $(ROM) \
	  --runner $(LEVELS_RUNNER) --work $(LEVELS_TEST_DIR) \
	  --levels $(LEVELS_DIR)
