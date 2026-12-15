RIG := $(BUILD)/oracle/rig
RIG_OBJDIR := $(BUILD)/oracle/rig-obj

RIG_PLATFORM_SRCS := bus.c sched.c io.c run.c vdp_io.c vdp_render.c backend_headless.c \
  sound.c ym2612.c psg.c audio.c z80_rt.c
RIG_PLATFORM_OBJS := $(addprefix $(RIG_OBJDIR)/,$(RIG_PLATFORM_SRCS:.c=.o)) \
  $(GAME_OBJDIR)/gen/z80/z80_driver.o
RIG_DEPS := $(patsubst %.o,%.d,$(filter $(RIG_OBJDIR)/%,$(RIG_PLATFORM_OBJS))) \
  $(RIG_OBJDIR)/main.o.d

# Musashi's m68k.h has the same name as the game's, so the absolute path is passed in.
# -include forces our 68000-only m68kconf.h, which the quoted #include in m68k.h would
# otherwise resolve to Musashi's default (68010/020) configuration first.
RIG_MAIN_FLAGS := -O2 -g -Isrc/platform -DMUSASHI_HEADER='"$(MUSASHI_SRC)/m68k.h"' \
  -DMUSASHI_CNF='"m68kconf.h"' -include oracle/m68k/m68kconf.h $(MUSASHI_INC)

.SECONDEXPANSION:

$(RIG_OBJDIR)/%.o: src/platform/%.c
	@mkdir -p $(dir $@)
	$(CC) -O2 -g -Isrc/platform -MMD -MF $(@:.o=.d) -c $< -o $@

$(RIG_OBJDIR)/main.o: oracle/rig/main.c oracle/rig/rules.h oracle/m68k/timing.h src/platform/m68k.h src/platform/bus.h \
    src/platform/hw.h src/platform/run.h src/platform/trace.h
	@mkdir -p $(dir $@)
	$(CC) $(RIG_MAIN_FLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

$(RIG): $(RIG_PLATFORM_OBJS) $(RIG_OBJDIR)/main.o $$(MUSASHI_OBJS)
	$(CC) $^ -lm -o $@

# The pattern rule names no headers; the compiler's -MMD files list every header an object
# actually read, so a header change rebuilds every rig object compiled against it.
-include $(wildcard $(sort $(RIG_DEPS)))

oracle: $(RIG)

DEFER ?=
RIG_DEFER_ARG := $(if $(DEFER),--defer $(DEFER))
RIG_MOVIES := $(if $(MOVIE),$(MOVIE),$(patsubst movies/%.txt,%,$(wildcard movies/*.txt)))
RIG_DIR := $(if $(DEFER),$(BUILD)/rig-defer,$(BUILD)/rig)
RIG_RUNS := $(patsubst %,$(RIG_DIR)/%/hashes.txt,$(RIG_MOVIES))
RIG_REF_RUNS := $(patsubst %,$(BUILD)/ref/%/hashes.txt,$(RIG_MOVIES))

$(RIG_DIR)/%/hashes.txt: movies/%.txt $(RIG) $(BUILD)/oracle/musashi_cycles.bin
	@mkdir -p $(RIG_DIR)
	@frames=$$(awk '/^# frames:/ { print $$3; exit }' $<); \
	if [ -z "$$frames" ]; then frames=3000; fi; \
	$(RIG) --cycles $(BUILD)/oracle/musashi_cycles.bin --rom $(ROM) \
	  $(RIG_DEFER_ARG) --out $(RIG_DIR)/$* --movie $< --frames $$frames \
	  --frame-every 60 --state-every 300

.PHONY: rig-run compare-rig check-rig-defer
rig-run: $(RIG_RUNS)

compare-rig: $(RIG_REF_RUNS) $(RIG_RUNS)
	@for name in $(RIG_MOVIES); do \
	  python3 tools/compare_runs.py $(BUILD)/ref/$$name $(RIG_DIR)/$$name --name rig-$$name; \
	done
	@echo "PASS: compare-rig (report only)"

check-rig-defer: $(RIG) $(BUILD)/oracle/musashi_cycles.bin
	@bash tests/rig/check_defer.sh "$(RIG)" "$(BUILD)/oracle/musashi_cycles.bin" \
	  "$(ROM)" "$(BUILD)/check-rig-defer"
