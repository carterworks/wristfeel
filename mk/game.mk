GAME_OBJDIR := $(BUILD)/game-obj
GAME_TRACE_OBJDIR := $(BUILD)/game-obj-trace
GAME_PLATFORM_SRCS := $(filter-out src/platform/backend_sdl.c,$(wildcard src/platform/*.c))
GAME_SHARED_SRCS = $(filter-out src/platform/backend_headless.c,$(GAME_PLATFORM_SRCS))
GAME_GAME_SRCS = $(wildcard src/game/*.c)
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

GAME_BINARIES := $(BUILD)/ristar-headless $(BUILD)/ristar $(BUILD)/ristar-trace
GAME_LIBS := $(SDL2_LIBS)

$(GAME_OBJDIR)/gen/%.o: $(BUILD)/gen/%.c $(BUILD)/gen/gen.h
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) -c $< -o $@

$(GAME_OBJDIR)/%.o: %.c $(GAME_HDRS)
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) -c $< -o $@

$(GAME_OBJDIR)/src/platform/backend_sdl.o: src/platform/backend_sdl.c $(GAME_HDRS)
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) $(SDL2_CFLAGS) -c $< -o $@

$(GAME_TRACE_OBJDIR)/gen/%.o: $(BUILD)/gen/%.c $(BUILD)/gen/gen.h
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) -DM68K_TRACE -c $< -o $@

$(GAME_TRACE_OBJDIR)/%.o: %.c $(GAME_HDRS)
	@mkdir -p $(dir $@)
	$(CC) $(GAME_CFLAGS) -DM68K_TRACE -c $< -o $@

$(BUILD)/ristar-headless: $(HEADLESS_OBJS)
	$(CC) -g $^ -lm -o $@

$(BUILD)/ristar: $(SDL_OBJS)
	$(CC) -g $^ $(SDL2_LIBS) -lm -o $@

$(BUILD)/ristar-trace: $(TRACE_OBJS)
	$(CC) -g $^ -lm -o $@

.PHONY: build game-binaries run-headless check-game-objects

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
	$(BUILD)/ristar-headless --rom $(ROM) --movie movies/$(MOVIE).txt \
	  --out $(BUILD)/run/$(MOVIE) --frames $(if $(FRAMES),$(FRAMES),600) \
	  --frame-every 60 --state-every 300

check-game-objects: build
	@set -u; \
	bad=0; n=0; \
	for b in $(GAME_BINARIES); do \
	  if [ ! -x "$$b" ]; then \
	    echo "FAIL: check-game-objects missing binary $$b"; exit 1; fi; \
	done; \
	for o in $(ALL_GAME_OBJS); do \
	  n=$$((n+1)); \
	  if [ ! -f "$$o" ]; then \
	    echo "FAIL: check-game-objects missing object $$o"; exit 1; fi; \
	  case "$$o" in oracle/*|$(BUILD)/oracle/*) \
	    echo "FAIL: check-game-objects oracle object $$o"; bad=1;; esac; \
	  if [ -n "$${GPGX_SRC:-}" ]; then \
	    case "$$o" in "$$GPGX_SRC"/*) \
	      echo "FAIL: check-game-objects reference-core object $$o"; bad=1;; esac; fi; \
	  if [ -n "$${MUSASHI_SRC:-}" ]; then \
	    case "$$o" in "$$MUSASHI_SRC"/*) \
	      echo "FAIL: check-game-objects reference-core object $$o"; bad=1;; esac; fi; \
	done; \
	for lib in $(GAME_LIBS); do \
	  case "$$lib" in -L*) dir=$${lib#-L};; /*) dir=$$lib;; *) continue;; esac; \
	  case "$$dir" in oracle/*|$(BUILD)/oracle/*) \
	    echo "FAIL: check-game-objects oracle library $$lib"; bad=1;; esac; \
	  if [ -n "$${GPGX_SRC:-}" ]; then \
	    case "$$dir" in "$$GPGX_SRC"/*) \
	      echo "FAIL: check-game-objects reference-core library $$lib"; bad=1;; esac; fi; \
	  if [ -n "$${MUSASHI_SRC:-}" ]; then \
	    case "$$dir" in "$$MUSASHI_SRC"/*) \
	      echo "FAIL: check-game-objects reference-core library $$lib"; bad=1;; esac; fi; \
	done; \
	[ "$$bad" -eq 0 ] || exit 1; \
	symbols=$$(nm $(GAME_BINARIES) 2>/dev/null | \
	  grep -E 'm68k_execute|m68ki_|m68k_pulse_reset|z80_run|YM2612|genesis_|vdp_ctrl_w|render_line_m5' || true); \
	if [ -n "$$symbols" ]; then \
	  echo "FAIL: check-game-objects reference-core symbols:"; \
	  echo "$$symbols"; exit 1; fi; \
	sdl=$$(grep -rlE '#[[:space:]]*include[[:space:]]*[<"](SDL|SDL2)' src \
	  --include='*.c' --include='*.h' | grep -v '^src/platform/backend_sdl.c$$' || true); \
	if [ -n "$$sdl" ]; then \
	  echo "FAIL: check-game-objects SDL include outside src/platform/backend_sdl.c:"; \
	  echo "$$sdl"; exit 1; fi; \
	echo "PASS: check-game-objects binaries=$(words $(GAME_BINARIES)) objects=$$n"
