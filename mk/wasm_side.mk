# Two-module web build (docs/notes/wasm_output.md, track L): the ROM-free platform
# is an Emscripten main module built once, and everything generated from the ROM is
# a side module that the main module loads at start-up. emcc builds the side module
# here; the Rust translator's own WebAssembly output is meant to replace it unchanged.
WEB_SIDE_EMPTY :=
WEB_SIDE_SPACE := $(WEB_SIDE_EMPTY) $(WEB_SIDE_EMPTY)
WEB_SIDE_COMMA := ,
WEB_SIDE_OBJDIR := $(BUILD)/web-side-obj
WEB_SIDE_OUTDIR := $(BUILD)/web-side
WEB_SIDE_MAIN_JS := $(WEB_SIDE_OUTDIR)/ristar-main.mjs
WEB_SIDE_MAIN_WASM := $(WEB_SIDE_OUTDIR)/ristar-main.wasm
WEB_SIDE_GAME := $(WEB_SIDE_OUTDIR)/ristar-game.wasm
WEB_SIDE_GAME_ABI := $(WEB_SIDE_OUTDIR)/ristar-game-abi.wasm

# web.mk is read after this file, so its WEB_CFLAGS is taken when a recipe runs.
WEB_SIDE_CFLAGS = $(WEB_CFLAGS) -fPIC

# gen_cycles.c comes out of the translator but is the same for every ROM (the
# 68000 opcode timing table), so it is ROM-free and stays with the platform.
WEB_SIDE_GAME_SRCS = $(filter-out $(BUILD)/gen/gen_cycles.c,$(GAME_GEN_SRCS))
WEB_SIDE_MAIN_SRCS = $(GAME_SHARED_SRCS) $(GAME_GAME_SRCS) src/platform/backend_headless.c \
  $(BUILD)/gen/gen_cycles.c
WEB_SIDE_GAME_OBJS = $(patsubst $(BUILD)/%.c,$(WEB_SIDE_OBJDIR)/%.o,$(WEB_SIDE_GAME_SRCS))
WEB_SIDE_MAIN_OBJS = $(patsubst $(BUILD)/%.c,$(WEB_SIDE_OBJDIR)/%.o,$(filter $(BUILD)/%,$(WEB_SIDE_MAIN_SRCS))) \
  $(patsubst %.c,$(WEB_SIDE_OBJDIR)/%.o,$(filter-out $(BUILD)/%,$(WEB_SIDE_MAIN_SRCS)))
WEB_SIDE_GAME_ABI_OBJ := $(WEB_SIDE_OBJDIR)/src/platform/game_module_abi.o

WEB_SIDE_GAME_EXPORTS := m68k_functab m68k_functab_len z80_driver_image
# Hidden visibility binds the game's own functions inside the side module: without
# it every fn_ would be exported and its table slot imported back through GOT.func.
WEB_SIDE_GAME_CFLAGS := -fvisibility=hidden
WEB_SIDE_GAME_LINK_FLAGS := -O2 -mtail-call -sSIDE_MODULE=2 \
  -sEXPORTED_FUNCTIONS=$(subst $(WEB_SIDE_SPACE),$(WEB_SIDE_COMMA),$(addprefix _,$(WEB_SIDE_GAME_EXPORTS)))
# The main module links against the ABI stand-in, which makes emcc export what the
# game module imports and accept what it will provide; AUTOLOAD_DYLIBS=0 keeps the
# stand-in's name out of the start-up list, and the loader names the real module
# in Module.dynamicLibraries instead.
WEB_SIDE_MAIN_LINK_FLAGS := -O2 -mtail-call -sMAIN_MODULE=2 -sAUTOLOAD_DYLIBS=0 \
  -sENVIRONMENT=node -sNODERAWFS=1 -sMODULARIZE=1 -sEXPORT_ES6=1 \
  -sEXPORT_NAME=createRistarMain -sALLOW_MEMORY_GROWTH=1 -sSTACK_SIZE=1048576 \
  -sEXIT_RUNTIME=1 -sERROR_ON_UNDEFINED_SYMBOLS=1

$(WEB_SIDE_GAME_OBJS): WEB_SIDE_VISIBILITY := $(WEB_SIDE_GAME_CFLAGS)

$(WEB_SIDE_OBJDIR)/gen/%.o: $(BUILD)/gen/%.c $(BUILD)/gen/gen.h
	@mkdir -p $(dir $@)
	$(WEB_EMCC) $(WEB_SIDE_CFLAGS) $(WEB_SIDE_VISIBILITY) -MMD -MF $(@:.o=.d) -c $< -o $@

# No platform source includes gen.h, and the site builds where there is none.
$(WEB_SIDE_OBJDIR)/%.o: %.c $(filter-out $(BUILD)/gen/gen.h,$(GAME_HDRS))
	@mkdir -p $(dir $@)
	$(WEB_EMCC) $(WEB_SIDE_CFLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

$(WEB_SIDE_GAME): $(WEB_SIDE_GAME_OBJS)
	@mkdir -p $(dir $@)
	$(WEB_EMCC) $(WEB_SIDE_GAME_LINK_FLAGS) $^ -o $@

$(WEB_SIDE_GAME_ABI): $(WEB_SIDE_GAME_ABI_OBJ)
	@mkdir -p $(dir $@)
	$(WEB_EMCC) -O2 -sSIDE_MODULE=1 $^ -o $@

$(WEB_SIDE_MAIN_JS) $(WEB_SIDE_MAIN_WASM) &: $(WEB_SIDE_MAIN_OBJS) $(WEB_SIDE_GAME_ABI)
	@mkdir -p $(dir $@)
	$(WEB_EMCC) $(WEB_SIDE_MAIN_LINK_FLAGS) $^ -o $(WEB_SIDE_MAIN_JS)

.PHONY: web-side-build web-side-binaries check-web-side-emcc

# The three game modules (emcc's, the Rust emitter's, and the web translator that makes
# the same one from the ROM) and the main module are built together, one make at a time:
# the suite runs their checks side by side and each check asks for this build.
web-side-build: rom-check
	@test -n "$(GAME_TRANSLATED_SRCS)" || \
	  { echo "FAIL: web-side-build build/gen has no generated C; run ./dev translate first"; exit 1; }
	@mkdir -p $(BUILD)
	+@flock $(BUILD)/.web-side-build.lock \
	  $(MAKE) --no-print-directory -j$(WEB_JOBS) web-side-binaries

web-side-binaries: $(WEB_SIDE_GAME) $(WEB_SIDE_MAIN_JS) $(WEB_SIDE_RUST_GAME) $(WEB_TRANSLATOR)

# Like web-smoke, this reads the native build/ristar-headless as the reference and
# never rebuilds it: the shared build tree may be in another worker's hands.
check-web-side-emcc: web-side-build
	@python3 tests/web/check_web_side_emcc.py

-include $(wildcard $(sort $(WEB_SIDE_GAME_OBJS:.o=.d) $(WEB_SIDE_MAIN_OBJS:.o=.d) $(WEB_SIDE_GAME_ABI_OBJ:.o=.d)))
