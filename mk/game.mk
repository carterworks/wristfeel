GAME_OBJDIR := $(BUILD)/game-obj
GAME_TRACE_OBJDIR := $(BUILD)/game-obj-trace
# Unwired work-in-progress files under src/platform must not enter the game link,
# so the hand-written sources are explicit: a task that wires a file adds it here.
GAME_PLATFORM_SRCS := \
  src/platform/backend_headless.c \
  src/platform/bus.c \
  src/platform/io.c \
  src/platform/m68k_rt.c \
  src/platform/main.c \
  src/platform/run.c \
  src/platform/sched.c \
  src/platform/vdp_io.c \
  src/platform/vdp_render.c
GAME_SHARED_SRCS = $(filter-out src/platform/backend_headless.c,$(GAME_PLATFORM_SRCS))
GAME_GAME_SRCS := src/game/ram_trampoline.c
GAME_HDRS = $(wildcard src/platform/*.h) $(wildcard src/game/*.h) $(BUILD)/gen/gen.h

GAME_CFLAGS := -O2 -g -Wall -Wextra -Wno-unused-label -Wno-unused-variable \
  -Wno-unused-but-set-variable -Isrc/platform -I$(BUILD)/gen

GAME_GEN_SRCS = $(wildcard $(BUILD)/gen/gen_*.c)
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
GAME_BINARIES := $(HEADLESS_BIN) $(SDL_BIN) $(TRACE_BIN)
GAME_LIBS := $(SDL2_LIBS)

$(GAME_OBJDIR)/gen/%.o: $(BUILD)/gen/%.c $(BUILD)/gen/gen.h
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

$(GAME_OBJDIR)/%.o: %.c $(GAME_HDRS)
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

$(GAME_OBJDIR)/src/platform/backend_sdl.o: src/platform/backend_sdl.c $(GAME_HDRS)
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) $(SDL2_CFLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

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
$(HEADLESS_BIN): $(HEADLESS_OBJS)
	$(CC) -g $^ -lm -o $@.tmp
	@mv $@.tmp $@

$(SDL_BIN): $(SDL_OBJS)
	$(CC) -g $^ $(SDL2_LIBS) -lm -o $@.tmp
	@mv $@.tmp $@

$(TRACE_BIN): $(TRACE_OBJS)
	$(CC) -g $^ -lm -o $@.tmp
	@mv $@.tmp $@

.PHONY: build game-binaries run-headless check-game-objects check-game-objects-final

# Generated function files are not known until translate has run, so the
# binary lists are rebuilt by a sub-make that parses the tree again.
build: rom-check
	+@$(MAKE) --no-print-directory translate
	+@$(MAKE) --no-print-directory -j$(JOBS) game-binaries

game-binaries: $(GAME_BINARIES)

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
	  --object-root $(GAME_OBJDIR)/gen/=$(BUILD)/gen/ \
	  --object-root $(GAME_OBJDIR)/= \
	  --object-root $(GAME_TRACE_OBJDIR)/gen/=$(BUILD)/gen/ \
	  --object-root $(GAME_TRACE_OBJDIR)/= \
	  --source-tree src \
	  --source-tree $(BUILD)/gen \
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
