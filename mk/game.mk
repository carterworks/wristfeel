GAME_OBJDIR := $(BUILD)/game-obj
GAME_TRACE_OBJDIR := $(BUILD)/game-obj-trace
# Unwired work-in-progress files under src/platform must not enter the game link,
# so the hand-written sources are explicit: a task that wires a file adds it here.
GAME_PLATFORM_SRCS := \
  src/platform/audio.c \
  src/platform/backend_headless.c \
  src/platform/bus.c \
  src/platform/io.c \
  src/platform/m68k_rt.c \
  src/platform/main.c \
  src/platform/psg.c \
  src/platform/run.c \
  src/platform/sched.c \
  src/platform/session.c \
  src/platform/sound.c \
  src/platform/trap_report.c \
  src/platform/vdp_io.c \
  src/platform/vdp_render.c \
  src/platform/ym2612.c \
  src/platform/z80_rt.c
GAME_SHARED_SRCS = $(filter-out src/platform/backend_headless.c,$(GAME_PLATFORM_SRCS))
# The same rule holds for hand-written functions: their sources come from the
# replacement lines in src/game/replacements.txt, never from a wildcard, so a
# directory under src/game/hand that no line names is not linked.
GAME_HAND_SRCS := $(shell python3 tools/hand_accept.py list)
ifneq ($(.SHELLSTATUS),0)
$(error tools/hand_accept.py list failed: $(GAME_HAND_SRCS))
endif
GAME_GAME_SRCS := src/game/ram_trampoline.c $(GAME_HAND_SRCS)
GAME_HDRS = $(wildcard src/platform/*.h) $(wildcard src/game/*.h) $(BUILD)/gen/gen.h

GAME_CFLAGS := -O2 -g -Wall -Wextra -Wno-unused-label -Wno-unused-variable \
  -Wno-unused-but-set-variable -Isrc/platform -I$(BUILD)/gen

GAME_TRANSLATED_SRCS = $(wildcard $(BUILD)/gen/gen_*.c)
GAME_Z80_DRIVER_SRC = $(BUILD)/gen/z80/z80_driver.c
GAME_GEN_SRCS = $(GAME_TRANSLATED_SRCS) $(GAME_Z80_DRIVER_SRC)
GAME_GEN_OBJS = $(patsubst $(BUILD)/gen/%.c,$(GAME_OBJDIR)/gen/%.o,$(GAME_GEN_SRCS))
GAME_SHARED_OBJS = $(patsubst %.c,$(GAME_OBJDIR)/%.o,$(GAME_SHARED_SRCS))
GAME_GAME_OBJS = $(patsubst %.c,$(GAME_OBJDIR)/%.o,$(GAME_GAME_SRCS))
HEADLESS_BACKEND_OBJ = $(GAME_OBJDIR)/src/platform/backend_headless.o
SDL_BACKEND_OBJ = $(GAME_OBJDIR)/src/platform/backend_sdl.o

TRACE_GEN_OBJS = $(patsubst $(GAME_OBJDIR)/%,$(GAME_TRACE_OBJDIR)/%,$(GAME_GEN_OBJS))
TRACE_SHARED_OBJS = $(patsubst $(GAME_OBJDIR)/%,$(GAME_TRACE_OBJDIR)/%,$(GAME_SHARED_OBJS))
TRACE_GAME_OBJS = $(patsubst $(GAME_OBJDIR)/%,$(GAME_TRACE_OBJDIR)/%,$(GAME_GAME_OBJS))
TRACE_BACKEND_OBJ = $(GAME_TRACE_OBJDIR)/src/platform/backend_headless.o

HEADLESS_OBJS = $(GAME_GEN_OBJS) $(GAME_SHARED_OBJS) $(GAME_GAME_OBJS) $(HEADLESS_BACKEND_OBJ)
SDL_OBJS = $(GAME_GEN_OBJS) $(GAME_SHARED_OBJS) $(GAME_GAME_OBJS) $(SDL_BACKEND_OBJ)
TRACE_OBJS = $(TRACE_GEN_OBJS) $(TRACE_SHARED_OBJS) $(TRACE_GAME_OBJS) $(TRACE_BACKEND_OBJ)
ALL_GAME_OBJS = $(sort $(HEADLESS_OBJS) $(SDL_OBJS) $(TRACE_OBJS))
GAME_DEPS = $(patsubst %.o,%.d,$(ALL_GAME_OBJS))

HEADLESS_BIN := $(BUILD)/ristar-headless
SDL_BIN := $(BUILD)/ristar
TRACE_BIN := $(BUILD)/ristar-trace
GAME_LIBS := $(SDL2_LIBS)

HAND_OBJS = $(patsubst %.c,$(GAME_OBJDIR)/%.o,$(GAME_HAND_SRCS)) \
  $(patsubst %.c,$(GAME_TRACE_OBJDIR)/%.o,$(GAME_HAND_SRCS))
HAND_SHIPPED_STAMP := $(BUILD)/hand/shipped.stamp

# Deferral-capable builds (-DM68K_DEFER) link the deferral set as a generated
# table. The shipped binaries above need none: a replaced function has no
# instruction boundary at a deferred address. ristar-trace-defer is what
# oracle/trace.mk runs when DEFER is set; it is built for DEFER, or for the
# game's own set when DEFER is empty.
DEFER ?=
GAME_DEFER_SET = $(if $(DEFER),$(DEFER),$(BUILD)/gen/deferred.txt)
DEFER_ROOT := $(BUILD)/defer
DEFER_RT_OBJ := $(DEFER_ROOT)/rt/m68k_rt.o
DEFER_RT_TRACE_OBJ := $(DEFER_ROOT)/rt-trace/m68k_rt.o
TRACE_DEFER_TABLE := $(DEFER_ROOT)/trace/defer_set.c
TRACE_DEFER_BIN := $(BUILD)/ristar-trace-defer
TRACE_DEFER_OBJS = $(filter-out $(GAME_TRACE_OBJDIR)/src/platform/m68k_rt.o,$(TRACE_OBJS)) \
  $(DEFER_RT_TRACE_OBJ) $(TRACE_DEFER_TABLE:.c=.o)

# Each binary has its link record rewritten only when its object list changes;
# a FORCE prerequisite or an always-running rule would make `make -q build/ristar`
# report out of date after every build. The decompiled records are created only
# once build/gen-decomp exists, so a plain ./dev build creates no decompiled path.
LINK_RECORDS_UPDATED := $(shell \
  write_record() { \
    record=$$1; shift; \
    mkdir -p $$(dirname "$$record"); \
    tmp="$$record.tmp.$$$$"; \
    : > "$$tmp"; \
    for object in "$$@"; do printf '%s\n' "$$object" >> "$$tmp"; done; \
    if cmp -s "$$tmp" "$$record"; then rm -f "$$tmp"; else mv "$$tmp" "$$record"; fi; \
  }; \
  write_record $(HEADLESS_BIN).objs $(HEADLESS_OBJS); \
  write_record $(SDL_BIN).objs $(SDL_OBJS); \
  write_record $(TRACE_BIN).objs $(TRACE_OBJS); \
  write_record $(TRACE_DEFER_BIN).objs $(TRACE_DEFER_OBJS); \
  if [ -d $(BUILD)/gen-decomp ]; then \
    write_record $(DECOMP_HEADLESS_BIN).objs $(DECOMP_HEADLESS_OBJS); \
    write_record $(DECOMP_SDL_BIN).objs $(DECOMP_SDL_OBJS); \
    write_record $(DECOMP_TRACE_BIN).objs $(DECOMP_TRACE_OBJS); \
    write_record $(DECOMP_TRACE_DEFER_BIN).objs $(DECOMP_TRACE_DEFER_OBJS); \
  fi)

# The no-hand build is the all-translated game for comparison: each hand_XXXXXX
# is a guaranteed tail call to the translated body orig_XXXXXX, and the game's
# deferral set is applied at run time, so it must equal the hand build frame for
# frame. Only the objects that differ live under build/nohand.
NOHAND_ROOT := $(BUILD)/nohand
NOHAND_DEFER ?= $(BUILD)/gen/deferred.txt
NOHAND_SHIM := $(NOHAND_ROOT)/hand_shim.c
NOHAND_TABLE := $(NOHAND_ROOT)/defer_set.c
NOHAND_EXTRA_OBJS = $(NOHAND_SHIM:.c=.o) $(NOHAND_TABLE:.c=.o)
NOHAND_HEADLESS_BIN := $(NOHAND_ROOT)/ristar-headless
NOHAND_TRACE_BIN := $(NOHAND_ROOT)/ristar-trace
NOHAND_HEADLESS_OBJS = $(GAME_GEN_OBJS) \
  $(filter-out $(GAME_OBJDIR)/src/platform/m68k_rt.o,$(GAME_SHARED_OBJS)) \
  $(DEFER_RT_OBJ) $(GAME_OBJDIR)/src/game/ram_trampoline.o \
  $(HEADLESS_BACKEND_OBJ) $(NOHAND_EXTRA_OBJS)
NOHAND_TRACE_OBJS = $(TRACE_GEN_OBJS) \
  $(filter-out $(GAME_TRACE_OBJDIR)/src/platform/m68k_rt.o,$(TRACE_SHARED_OBJS)) \
  $(DEFER_RT_TRACE_OBJ) $(GAME_TRACE_OBJDIR)/src/game/ram_trampoline.o \
  $(TRACE_BACKEND_OBJ) $(NOHAND_EXTRA_OBJS)

GAME_BINARIES := $(HEADLESS_BIN) $(SDL_BIN) $(TRACE_BIN) $(TRACE_DEFER_BIN) \
  $(NOHAND_HEADLESS_BIN) $(NOHAND_TRACE_BIN)

$(GAME_OBJDIR)/gen/%.o: $(BUILD)/gen/%.c $(BUILD)/gen/gen.h
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

$(GAME_OBJDIR)/%.o: %.c $(GAME_HDRS)
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

$(GAME_OBJDIR)/src/platform/backend_sdl.o: src/platform/backend_sdl.c $(GAME_HDRS)
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) $(SDL2_CFLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

# The pattern rules above know only gen.h; the translated Z80 driver also
# includes src/platform/z80.h.
$(GAME_OBJDIR)/gen/z80/z80_driver.o $(GAME_TRACE_OBJDIR)/gen/z80/z80_driver.o: $(GAME_HDRS)

$(GAME_TRACE_OBJDIR)/gen/%.o: $(BUILD)/gen/%.c $(BUILD)/gen/gen.h
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) -DM68K_TRACE -MMD -MF $(@:.o=.d) -c $< -o $@

$(GAME_TRACE_OBJDIR)/%.o: %.c $(GAME_HDRS)
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) -DM68K_TRACE -MMD -MF $(@:.o=.d) -c $< -o $@

# The dependency files are what proves that no game object pulls in oracle code.
# They are generated without code generation so that an existing build tree needs
# no rebuild for the check to run.
$(GAME_OBJDIR)/gen/%.d: $(BUILD)/gen/%.c $(BUILD)/gen/gen.h
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) -MM -MT $(@:.d=.o) -MF $@ $<

$(GAME_OBJDIR)/%.d: %.c $(GAME_HDRS)
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) -MM -MT $(@:.d=.o) -MF $@ $<

$(GAME_OBJDIR)/src/platform/backend_sdl.d: src/platform/backend_sdl.c $(GAME_HDRS)
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) $(SDL2_CFLAGS) -MM -MT $(@:.d=.o) -MF $@ $<

$(GAME_TRACE_OBJDIR)/gen/%.d: $(BUILD)/gen/%.c $(BUILD)/gen/gen.h
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) -DM68K_TRACE -MM -MT $(@:.d=.o) -MF $@ $<

$(GAME_TRACE_OBJDIR)/%.d: %.c $(GAME_HDRS)
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) -DM68K_TRACE -MM -MT $(@:.d=.o) -MF $@ $<

# ld unlinks its output file before writing it, so a failed link would destroy the
# binary other workers are using; link to a temporary name and rename on success.
$(HEADLESS_BIN): $(HEADLESS_OBJS) $(HEADLESS_BIN).objs
	$(CC) -g $(filter %.o,$^) -lm -o $@.tmp
	@mv $@.tmp $@

$(SDL_BIN): $(SDL_OBJS) $(SDL_BIN).objs
	$(CC) -g $(filter %.o,$^) $(SDL2_LIBS) -lm -o $@.tmp
	@mv $@.tmp $@

$(TRACE_BIN): $(TRACE_OBJS) $(TRACE_BIN).objs
	$(CC) -g $(filter %.o,$^) -lm -o $@.tmp
	@mv $@.tmp $@

$(HEADLESS_BIN) $(SDL_BIN) $(TRACE_BIN) $(HAND_OBJS): | $(HAND_SHIPPED_STAMP)
$(HAND_OBJS) $(HAND_OBJS:.o=.d): $(BUILD)/gen/names.h

# A shipped hand-written file must be byte for byte the file the leaf verifier
# passed (review 0005 P1); tools/hand_accept.py records the hashes at acceptance.
$(HAND_SHIPPED_STAMP): src/game/replacements.txt tools/hand_accept.py \
    $(wildcard src/game/hand/*/*)
	@python3 tools/hand_accept.py check-shipped
	@mkdir -p $(dir $@)
	@touch $@

$(DEFER_RT_OBJ): src/platform/m68k_rt.c $(GAME_HDRS)
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) -DM68K_DEFER -MMD -MF $(@:.o=.d) -c $< -o $@

$(DEFER_RT_TRACE_OBJ): src/platform/m68k_rt.c $(GAME_HDRS)
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) -DM68K_TRACE -DM68K_DEFER -MMD -MF $(@:.o=.d) -c $< -o $@

# The tables are regenerated on every run but rewritten only when the set
# changes, so a binary is relinked exactly when its set differs.
.PHONY: defer-table-always
$(TRACE_DEFER_TABLE): defer-table-always $(BUILD)/gen/functions.json
	@python3 tools/m68k/deferral.py table --functions $(BUILD)/gen/functions.json \
	  --replacements src/game/replacements.txt --set $(GAME_DEFER_SET) \
	  --out $@ --copy $(TRACE_DEFER_BIN).set

$(NOHAND_TABLE): defer-table-always $(BUILD)/gen/functions.json
	@python3 tools/m68k/deferral.py table --functions $(BUILD)/gen/functions.json \
	  --replacements src/game/replacements.txt --set $(NOHAND_DEFER) \
	  --out $@ --copy $(NOHAND_ROOT)/deferred.txt

$(NOHAND_SHIM): src/game/replacements.txt tools/hand_accept.py
	@mkdir -p $(dir $@)
	@python3 tools/hand_accept.py shim --out $@

$(DEFER_ROOT)/%.o: $(DEFER_ROOT)/%.c $(BUILD)/gen/gen.h
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

$(NOHAND_ROOT)/%.o: $(NOHAND_ROOT)/%.c $(BUILD)/gen/gen.h
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

$(TRACE_DEFER_BIN): $(TRACE_DEFER_OBJS) $(TRACE_DEFER_BIN).objs
	$(CC) -g $(filter %.o,$^) -lm -o $@.tmp
	@mv $@.tmp $@

$(NOHAND_HEADLESS_BIN): $(NOHAND_HEADLESS_OBJS)
	$(CC) -g $^ -lm -o $@.tmp
	@mv $@.tmp $@

$(NOHAND_TRACE_BIN): $(NOHAND_TRACE_OBJS)
	$(CC) -g $^ -lm -o $@.tmp
	@mv $@.tmp $@

.PHONY: build game-binaries run-headless check-game-objects check-game-objects-final \
  trace-defer nohand

# Generated function files are not known until translate has run, so the
# binary lists are rebuilt by a sub-make that parses the tree again.
build: rom-check
	+@$(MAKE) --no-print-directory translate
	+@$(MAKE) --no-print-directory -j$(JOBS) game-binaries
	@echo "PASS: build"

game-binaries: $(GAME_BINARIES)

trace-defer: rom-check
	+@$(MAKE) --no-print-directory translate
	+@$(MAKE) --no-print-directory -j$(JOBS) $(TRACE_DEFER_BIN)

nohand: rom-check
	+@$(MAKE) --no-print-directory translate
	+@$(MAKE) --no-print-directory -j$(JOBS) $(NOHAND_HEADLESS_BIN) $(NOHAND_TRACE_BIN)

run-headless: build
	@test -n "$(MOVIE)" || { echo "FAIL: run-headless needs MOVIE=<name>"; exit 1; }
	@rm -rf $(BUILD)/run/$(MOVIE)
	@mkdir -p $(BUILD)/run
	$(HEADLESS_BIN) --rom $(ROM) --movie movies/$(MOVIE).txt \
	  --out $(BUILD)/run/$(MOVIE) --frames $(if $(FRAMES),$(FRAMES),600) \
	  --frame-every 60 --state-every 300

check-game-objects: build
	+@$(MAKE) --no-print-directory check-game-objects-final

# Names the game binaries may define although no game object does: the C runtime
# start and exit stubs from crt1.o/crti.o/crtbegin.o and libgcc's transaction
# memory clones. SDL is linked dynamically, so it contributes no defined symbol.
GAME_CRT_SYMBOLS := _start _init _fini data_start register_tm_clones \
  deregister_tm_clones frame_dummy __do_global_dtors_aux

# Names the oracle cores define and the game legitimately defines too: the test
# harnesses under oracle/ provide stubs with the names of src/platform functions,
# and clang emits the same local copies of libc printf helpers on both sides.
GAME_SHARED_SYMBOLS := main m68k_run m68k_sync io_reset vdp_reset vdp_dma_update \
  psg_reset psg_write sound_init sound_reset z80_reset z80_run \
  _ZL7fprintfP8_IO_FILEU17pass_object_size1PKcz \
  _ZL8snprintfPcU17pass_object_size1mPKcz

GAME_ORACLE_CORE_OBJS = $(sort $(MUSASHI_OBJS) $(REFEMU_OBJS) $(DIFFTEST_MUSASHI_OBJS))

check-game-objects-final: $(GAME_DEPS)
	@set -u; \
	sdl=$$(grep -rlE '#[[:space:]]*include[[:space:]]*[<"](SDL|SDL2)' src --include='*.c' --include='*.h'); \
	status=$$?; \
	if [ "$$status" -gt 1 ]; then \
	  echo "FAIL: check-game-objects the SDL include scan failed with grep status $$status"; exit 1; fi; \
	case "$$sdl" in \
	  ""|src/platform/backend_sdl.c) ;; \
	  *) echo "FAIL: check-game-objects SDL include outside src/platform/backend_sdl.c:"; \
	     echo "$$sdl"; exit 1 ;; \
	esac; \
	tools/check_game_objects.sh \
	  --binary $(HEADLESS_BIN) $(HEADLESS_OBJS) \
	  --binary $(SDL_BIN) $(SDL_OBJS) \
	  --binary $(TRACE_BIN) $(TRACE_OBJS) \
	  --binary $(TRACE_DEFER_BIN) $(TRACE_DEFER_OBJS) \
	  --binary $(NOHAND_HEADLESS_BIN) $(NOHAND_HEADLESS_OBJS) \
	  --binary $(NOHAND_TRACE_BIN) $(NOHAND_TRACE_OBJS) \
	  --object-root $(GAME_OBJDIR)/gen/=$(BUILD)/gen/ \
	  --object-root $(GAME_OBJDIR)/= \
	  --object-root $(GAME_TRACE_OBJDIR)/gen/=$(BUILD)/gen/ \
	  --object-root $(GAME_TRACE_OBJDIR)/= \
	  --object-root $(DEFER_ROOT)/rt/=src/platform/ \
	  --object-root $(DEFER_ROOT)/rt-trace/=src/platform/ \
	  --object-root $(DEFER_ROOT)/=$(DEFER_ROOT)/ \
	  --object-root $(NOHAND_ROOT)/=$(NOHAND_ROOT)/ \
	  --source-tree src \
	  --source-tree $(BUILD)/gen \
	  --source-tree $(DEFER_ROOT) \
	  --source-tree $(NOHAND_ROOT) \
	  $(foreach symbol,$(GAME_CRT_SYMBOLS),--allow-symbol $(symbol)) \
	  $(foreach symbol,$(GAME_SHARED_SYMBOLS),--shared-symbol $(symbol)) \
	  $(foreach object,$(GAME_ORACLE_CORE_OBJS),--oracle-object $(object)) \
	  $(foreach lib,$(GAME_LIBS),--lib $(lib))

CHECK_GAME_OBJECTS_SELFTEST := tests/build/test_check_game_objects.sh
CHECK_GAME_OBJECTS_SELFTEST_DIR := $(BUILD)/check-game-objects-selftest

.PHONY: check-game-objects-selftest
check-game-objects-selftest:
	@bash $(CHECK_GAME_OBJECTS_SELFTEST) tools/check_game_objects.sh "$(CC)" \
	  $(CHECK_GAME_OBJECTS_SELFTEST_DIR)

# The pattern rules name only gen.h or GAME_HDRS; the compiler's -MMD files list
# every header an object really read, so a struct or header change rebuilds every
# object compiled against it (a translated object whose gen_NNN.c is unchanged too).
-include $(wildcard $(GAME_DEPS) $(HAND_OBJS:.o=.d) $(TRACE_DEFER_OBJS:.o=.d) \
  $(NOHAND_HEADLESS_OBJS:.o=.d) $(NOHAND_TRACE_OBJS:.o=.d))
