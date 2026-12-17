# The trap report names the build: the commit it was built from and the number
# of edges in db/indirect.txt at build time. The header is refreshed at make
# parse time and replaced only when its content differs: a FORCE prerequisite
# would make `make -q build/ristar` report out of date even when nothing changed.
TRAP_REPORT_ID := $(BUILD)/trap_report/build_id.h
TRAP_REPORT_OBJS := $(GAME_OBJDIR)/src/platform/trap_report.o $(GAME_TRACE_OBJDIR)/src/platform/trap_report.o

TRAP_REPORT_ID_UPDATED := $(shell \
  mkdir -p $(dir $(TRAP_REPORT_ID)); \
  commit=$$(git rev-parse --short HEAD 2>/dev/null || echo unknown); \
  tmp=$(TRAP_REPORT_ID).tmp.$$$$; \
  { echo "#define TRAP_REPORT_BUILD \"commit $$commit at build time\""; \
    echo "#define TRAP_REPORT_DB_EDGES $$(grep -c . db/indirect.txt)"; } >$$tmp; \
  if cmp -s $$tmp $(TRAP_REPORT_ID); then rm -f $$tmp; \
  else mv $$tmp $(TRAP_REPORT_ID); fi)

$(TRAP_REPORT_OBJS) $(TRAP_REPORT_OBJS:.o=.d): $(TRAP_REPORT_ID) $(BUILD)/gen/names.h
$(TRAP_REPORT_OBJS) $(TRAP_REPORT_OBJS:.o=.d): GAME_CFLAGS += -include $(TRAP_REPORT_ID)
# The web build compiles it without the build identity; its reports say so.
$(BUILD)/web-obj/src/platform/trap_report.o: $(BUILD)/gen/names.h

$(TRAP_REPORT_ID): db/indirect.txt
	@mkdir -p $(dir $@)
	@commit=$$(git rev-parse --short HEAD 2>/dev/null || echo unknown); \
	  tmp=$@.tmp.$$$$; \
	  { echo "#define TRAP_REPORT_BUILD \"commit $$commit at build time\""; \
	    echo "#define TRAP_REPORT_DB_EDGES $$(grep -c . db/indirect.txt)"; } >$$tmp; \
	  if cmp -s $$tmp $@; then rm -f $$tmp; else mv $$tmp $@; fi

.PHONY: trap-to-db
trap-to-db:
	@test -n "$(REPORT)" || { echo "trap-to-db: give the report: ./dev trap-to-db REPORT=<path to a .trap file> [APPLY=1]" >&2; exit 2; }
	@python3 tools/trap_to_db.py "$(REPORT)" --rom "$(ROM)" $(if $(filter 1,$(APPLY)),--apply)

# check-trap-report provokes a real trap without touching db/: test binaries
# link the game's objects with a function table that lacks one target, which
# is what the runtime sees when the database lacks the edge to it; trap-to-db
# then runs on a scratch copy of db/ without that edge.
TRAP_CHECK_EDGE ?= j 006C8E 004C4C
TRAP_CHECK_MOVIE ?= movies/level1.txt
TRAP_CHECK_TARGET = $(word 3,$(TRAP_CHECK_EDGE))
TRAP_CHECK_DIR = $(BUILD)/trap-report-check/without_$(TRAP_CHECK_TARGET)
TRAP_CHECK_HEADLESS = $(TRAP_CHECK_DIR)/ristar-headless
TRAP_CHECK_SDL = $(TRAP_CHECK_DIR)/ristar-sdl-input
TRAP_CHECK_KEEP = $(filter-out $(GAME_OBJDIR)/gen/gen_functab.o,$(1))

.PRECIOUS: $(BUILD)/trap-report-check/without_%/gen_functab.c $(BUILD)/trap-report-check/without_%/gen_functab.o

$(BUILD)/trap-report-check/without_%/gen_functab.c: $(BUILD)/gen/gen_functab.c
	@mkdir -p $(dir $@)
	@grep -v '^  { 0x$*u, fn_$* },$$' $< >$@.tmp
	@test $$(($$(wc -l <$<) - $$(wc -l <$@.tmp))) = 1 || { echo "FAIL: check-trap-report $* is not one entry of $<"; exit 1; }
	@mv $@.tmp $@

$(BUILD)/trap-report-check/without_%/gen_functab.o: $(BUILD)/trap-report-check/without_%/gen_functab.c $(BUILD)/gen/gen.h
	$(CC) $(GAME_CFLAGS) -c $< -o $@

$(BUILD)/trap-report-check/without_%/ristar-headless: $(BUILD)/trap-report-check/without_%/gen_functab.o $(HEADLESS_OBJS)
	$(CC) -g $(call TRAP_CHECK_KEEP,$^) -lm -o $@

$(BUILD)/trap-report-check/without_%/ristar-sdl-input: $(BUILD)/trap-report-check/without_%/gen_functab.o $(SDL_OBJS) $(SDL_INPUT_SCRIPT_OBJ)
	$(CC) -g $(call TRAP_CHECK_KEEP,$^) $(SDL2_LIBS) -lm -Wl,--wrap=SDL_PollEvent -Wl,--wrap=plat_pace_frame -o $@

.PHONY: check-trap-report
check-trap-report: $(ROM) $(HEADLESS_BIN) $(TRAP_CHECK_HEADLESS) $(TRAP_CHECK_SDL)
	@SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy python3 tools/slot_pool.py exclusive check-trap-report -- \
	  tests/sdl/without_devices.sh bash tests/trap_report/check.sh "$(TRAP_CHECK_HEADLESS)" "$(TRAP_CHECK_SDL)" "$(HEADLESS_BIN)" \
	  "$(ROM)" "$(TRAP_CHECK_MOVIE)" "$(TRAP_CHECK_DIR)/work" db "$(if $(TRAP_TO_DB),$(TRAP_TO_DB),tools/trap_to_db.py)" \
	  $(TRAP_CHECK_EDGE)
