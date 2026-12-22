# The trap report reads its build identity from build/build-id.txt beside the
# running binary, and its database edge count from this make parse. The side
# file is refreshed at parse time and replaced only when its content differs;
# it is an input of no compile or link rule, so a commit never recompiles or
# relinks. TRAP_REPORT_SIDE_FILE_UPDATED is assigned to force the parse-time run.
TRAP_REPORT_SIDE_FILE := $(BUILD)/build-id.txt
TRAP_REPORT_OBJS := $(GAME_OBJDIR)/src/platform/trap_report.o $(GAME_TRACE_OBJDIR)/src/platform/trap_report.o
TRAP_REPORT_DB_EDGES := $(shell grep -c . db/indirect.txt)
TRAP_REPORT_SIDE_FILE_UPDATED := $(shell python3 tools/build-id.py $(TRAP_REPORT_SIDE_FILE))

$(TRAP_REPORT_OBJS) $(TRAP_REPORT_OBJS:.o=.d): $(BUILD)/gen/names.h db/indirect.txt
$(TRAP_REPORT_OBJS) $(TRAP_REPORT_OBJS:.o=.d): GAME_CFLAGS += -DTRAP_REPORT_DB_EDGES=$(TRAP_REPORT_DB_EDGES)
# The web build compiles it without the side file; its reports use the fallback string.
$(BUILD)/web-obj/src/platform/trap_report.o $(BUILD)/web-side-obj/src/platform/trap_report.o: $(BUILD)/gen/names.h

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
	@cmp -s $(TRAP_REPORT_SIDE_FILE) $(@D)/build-id.txt || cp $(TRAP_REPORT_SIDE_FILE) $(@D)/build-id.txt

$(BUILD)/trap-report-check/without_%/ristar-sdl-input: $(BUILD)/trap-report-check/without_%/gen_functab.o $(SDL_OBJS) $(SDL_INPUT_SCRIPT_OBJ)
	$(CC) -g $(call TRAP_CHECK_KEEP,$^) $(SDL2_LIBS) -lm -Wl,--wrap=SDL_PollEvent -Wl,--wrap=plat_pace_frame -o $@
	@cmp -s $(TRAP_REPORT_SIDE_FILE) $(@D)/build-id.txt || cp $(TRAP_REPORT_SIDE_FILE) $(@D)/build-id.txt

.PHONY: check-trap-report
check-trap-report: $(ROM) $(HEADLESS_BIN) $(TRAP_CHECK_HEADLESS) $(TRAP_CHECK_SDL)
	@SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy python3 tools/slot_pool.py exclusive check-trap-report -- \
	  tests/sdl/without_devices.sh bash tests/trap_report/check.sh "$(TRAP_CHECK_HEADLESS)" "$(TRAP_CHECK_SDL)" "$(HEADLESS_BIN)" \
	  "$(ROM)" "$(TRAP_CHECK_MOVIE)" "$(TRAP_CHECK_DIR)/work" db "$(if $(TRAP_TO_DB),$(TRAP_TO_DB),tools/trap_to_db.py)" \
	  $(TRAP_CHECK_EDGE)
