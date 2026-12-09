RIG := $(BUILD)/oracle/rig
RIG_OBJDIR := $(BUILD)/oracle/rig-obj

RIG_PLATFORM_SRCS := bus.c sched.c io.c run.c vdp_io.c vdp_render.c backend_headless.c
RIG_PLATFORM_OBJS := $(addprefix $(RIG_OBJDIR)/,$(RIG_PLATFORM_SRCS:.c=.o))

# Musashi's m68k.h has the same name as the game's, so the absolute path is passed in.
# -include forces our 68000-only m68kconf.h, which the quoted #include in m68k.h would
# otherwise resolve to Musashi's default (68010/020) configuration first.
RIG_MAIN_FLAGS := -O2 -g -Isrc/platform -DMUSASHI_HEADER='"$(MUSASHI_SRC)/m68k.h"' \
  -DMUSASHI_CNF='"m68kconf.h"' -include oracle/m68k/m68kconf.h $(MUSASHI_INC)

.SECONDEXPANSION:

$(RIG_OBJDIR)/%.o: src/platform/%.c
	@mkdir -p $(dir $@)
	$(CC) -O2 -g -Isrc/platform -c $< -o $@

$(RIG_OBJDIR)/main.o: oracle/rig/main.c src/platform/m68k.h src/platform/bus.h \
    src/platform/hw.h src/platform/run.h src/platform/trace.h
	@mkdir -p $(dir $@)
	$(CC) $(RIG_MAIN_FLAGS) -c $< -o $@

$(RIG): $(RIG_PLATFORM_OBJS) $(RIG_OBJDIR)/main.o $$(MUSASHI_OBJS)
	$(CC) $^ -lm -o $@

oracle: $(RIG)

RIG_RUNS := $(patsubst movies/%.txt,$(BUILD)/rig/%/hashes.txt,$(wildcard movies/*.txt))

$(BUILD)/rig/%/hashes.txt: movies/%.txt $(RIG) $(BUILD)/oracle/musashi_cycles.bin
	@mkdir -p $(BUILD)/rig
	@frames=$$(awk '/^# frames:/ { print $$3; exit }' $<); \
	if [ -z "$$frames" ]; then frames=3000; fi; \
	$(RIG) --cycles $(BUILD)/oracle/musashi_cycles.bin --rom $(ROM) \
	  --out $(BUILD)/rig/$* --movie $< --frames $$frames --frame-every 60 --state-every 300

.PHONY: rig-run compare-rig
rig-run: $(RIG_RUNS)

compare-rig: $(REF_RUNS) $(RIG_RUNS)
	@for movie in $(wildcard movies/*.txt); do \
	  name=$$(basename $$movie .txt); \
	  python3 tools/compare_runs.py $(BUILD)/ref/$$name $(BUILD)/rig/$$name --name rig-$$name; \
	done
	@echo "PASS: compare-rig (report only)"
