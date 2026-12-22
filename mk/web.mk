WEB_OBJDIR := $(BUILD)/web-obj
WEB_OUTDIR := $(BUILD)/web
WEB_JS := $(WEB_OUTDIR)/ristar-headless.js
WEB_WASM := $(WEB_OUTDIR)/ristar-headless.wasm
# Everything a web server serves, and nothing else: no file here comes from the ROM.
WEB_SITE_DIR := $(BUILD)/site
WEB_BROWSER_JS := $(WEB_SITE_DIR)/ristar-web.js
WEB_BROWSER_WASM := $(WEB_SITE_DIR)/ristar-web.wasm
WEB_BROWSER_RECORD := $(WEB_OUTDIR)/ristar-web.js.objs

WEB_EMCC ?= emcc
WEB_CFLAGS := -O2 -mtail-call -Wall -Wextra -Wno-unused-label -Wno-unused-variable \
  -Wno-unused-but-set-variable -Isrc/platform -I$(BUILD)/gen
# NODERAWFS gives the smoke test the real file system, so the ROM and movie paths are
# the same as for the native binary. EXIT_RUNTIME forwards main's exit code and lets a
# trap's stderr message reach node instead of leaving the module suspended.
WEB_LINK_FLAGS := -O2 -mtail-call -sENVIRONMENT=node -sNODERAWFS=1 \
  -sALLOW_MEMORY_GROWTH=1 -sSTACK_SIZE=1048576 -sEXIT_RUNTIME=1 \
  -sERROR_ON_UNDEFINED_SYMBOLS=1

# The page runs the module in a plain Web Worker: main never returns between frames
# and blocks in web_pace(), which is allowed in a worker and lets the page stay
# responsive. SharedArrayBuffer carries the pad, frame counter and pixels; that is
# why web_serve.py sends COOP/COEP. No pthread runtime and no Asyncify.
# The game is a side module the page translates from the player's ROM, so this is a main
# module, linked against the same stand-in as in mk/wasm_side.mk.
WEB_BROWSER_LINK_FLAGS := -O2 -mtail-call -sMAIN_MODULE=2 -sAUTOLOAD_DYLIBS=0 -sENVIRONMENT=web,worker -sMODULARIZE=1 \
  -sEXPORT_NAME=createRistar -sINVOKE_RUN=0 -sFORCE_FILESYSTEM=1 \
  -sEXPORTED_RUNTIME_METHODS=HEAPU8,FS,callMain \
  -sALLOW_MEMORY_GROWTH=1 -sSTACK_SIZE=1048576 -sEXIT_RUNTIME=1 \
  -sERROR_ON_UNDEFINED_SYMBOLS=1

WEB_BACKEND_SRC := $(patsubst $(GAME_OBJDIR)/%.o,%.c,$(HEADLESS_BACKEND_OBJ))
WEB_SRCS := $(GAME_SHARED_SRCS) $(GAME_GAME_SRCS) $(WEB_BACKEND_SRC)
WEB_GEN_OBJS := $(patsubst $(BUILD)/gen/%.c,$(WEB_OBJDIR)/gen/%.o,$(GAME_GEN_SRCS))
WEB_OBJS := $(WEB_GEN_OBJS) $(patsubst %.c,$(WEB_OBJDIR)/%.o,$(WEB_SRCS))

WEB_BROWSER_BACKEND_SRC := src/platform/backend_web.c
WEB_BROWSER_SRCS := $(GAME_SHARED_SRCS) $(GAME_GAME_SRCS) $(WEB_BROWSER_BACKEND_SRC)
# The site builds without the ROM (CI has none), so its opcode timing table is printed by
# the translator instead of taken from build/gen, which only a translation fills.
WEB_SITE_CYCLES := $(BUILD)/site-gen/gen_cycles.c
WEB_BROWSER_OBJS := $(WEB_SIDE_OBJDIR)/site-gen/gen_cycles.o \
  $(patsubst %.c,$(WEB_SIDE_OBJDIR)/%.o,$(WEB_BROWSER_SRCS))

WEB_RECORDS_UPDATED := $(shell \
  write_record() { \
    record=$$1; shift; \
    mkdir -p $$(dirname "$$record"); \
    tmp="$$record.tmp.$$$$"; \
    : > "$$tmp"; \
    for object in "$$@"; do printf '%s\n' "$$object" >> "$$tmp"; done; \
    if cmp -s "$$tmp" "$$record"; then rm -f "$$tmp"; else mv "$$tmp" "$$record"; fi; \
  }; \
  if [ -d $(BUILD)/gen ]; then \
    write_record $(WEB_JS).objs $(WEB_OBJS); \
  fi; \
  write_record $(WEB_BROWSER_RECORD) $(WEB_BROWSER_OBJS))

WEB_SITE_FILES := index.html style.css shared.js main.js worker.js audio.js isolate.js
WEB_SITE = $(addprefix $(WEB_SITE_DIR)/,$(WEB_SITE_FILES) ristar-translator.wasm version.js \
  licenses.txt) $(WEB_BROWSER_JS)
WEB_PORT ?= 8123

WEB_JOBS ?= 2
# oracle/trace.mk sets MOVIE/FRAMES ?= for the trace targets, so a file-origin
# value is that default and not a user request; only command line or environment
# values select the smoke run.
WEB_SMOKE_MOVIE := $(if $(filter file undefined,$(origin MOVIE)),idle,$(MOVIE))
WEB_SMOKE_FRAMES := $(if $(filter file undefined,$(origin FRAMES)),300,$(FRAMES))

$(WEB_OBJDIR)/gen/%.o: $(BUILD)/gen/%.c $(BUILD)/gen/gen.h
	@mkdir -p $(dir $@)
	$(WEB_EMCC) $(WEB_CFLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

$(WEB_OBJDIR)/%.o: %.c $(GAME_HDRS)
	@mkdir -p $(dir $@)
	$(WEB_EMCC) $(WEB_CFLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

$(WEB_JS) $(WEB_WASM) &: $(WEB_OBJS) $(WEB_JS).objs $(wildcard $(BUILD)/gen/used_ops.txt)
	@mkdir -p $(dir $@)
	$(WEB_EMCC) $(WEB_LINK_FLAGS) $(filter %.o,$^) -o $(WEB_JS)

$(WEB_BROWSER_JS) $(WEB_BROWSER_WASM) &: $(WEB_BROWSER_OBJS) $(WEB_SIDE_GAME_ABI) $(WEB_BROWSER_RECORD)
	@mkdir -p $(dir $@)
	$(WEB_EMCC) $(WEB_BROWSER_LINK_FLAGS) $(filter %.o %.wasm,$^) -o $(WEB_BROWSER_JS)

$(addprefix $(WEB_SITE_DIR)/,$(WEB_SITE_FILES)): $(WEB_SITE_DIR)/%: web/%
	@mkdir -p $(dir $@)
	cp $< $@

$(WEB_SITE_DIR)/ristar-translator.wasm: $(BUILD)/web-translator/ristar-translator.wasm
	@mkdir -p $(dir $@)
	cp $< $@

$(WEB_SITE_DIR)/version.js: $(WEB_SITE_DIR)/ristar-translator.wasm
	printf 'self.RISTAR_TRANSLATOR_ID = "%s";\n' "$$(sha256sum $< | cut -c1-16)" > $@

# Copied into place, so that a failed run leaves no partial file that looks up to date.
$(WEB_SITE_DIR)/licenses.txt: tools/web_notices.py $(RUST_SOURCES)
	@mkdir -p $(dir $@) $(BUILD)/site-gen
	python3 $< --emscripten-root "$$(em-config EMSCRIPTEN_ROOT)" \
	  --crates-manifest $(RUST_DIR)/Cargo.toml > $(BUILD)/site-gen/licenses.txt
	cp $(BUILD)/site-gen/licenses.txt $@

.PHONY: web-build web-binaries web-site check-web-site web-smoke web-check web-check-objects web-serve \
  check-web-exact check-web-exact-control

web-build: rom-check
	@test -n "$(GAME_TRANSLATED_SRCS)" || \
	  { echo "FAIL: web-build build/gen has no generated C; run ./dev translate first"; exit 1; }
	+@$(MAKE) --no-print-directory -j$(WEB_JOBS) web-binaries

web-binaries: $(WEB_JS) $(WEB_SITE)

# The native binary is the reference, but it belongs to the shared build tree and
# another worker may be translating or editing it; this target must not rebuild it.
web-smoke: web-build
	MOVIE=$(WEB_SMOKE_MOVIE) FRAMES=$(WEB_SMOKE_FRAMES) \
	  bash tests/web/smoke.sh

web-check: web-build
	bash tests/web/check.sh

web-serve: web-build
	@echo "http://127.0.0.1:$(WEB_PORT)/"
	python3 tools/web_serve.py --port $(WEB_PORT)

# The release module keeps a name section with its exports only; wasm-ld strips
# local names unless the link carries DWARF, and a -g module names locals
# "name_<function index>", which no object symbol can match. So the module side
# proves the export set and the object side proves every linked wasm object comes
# from src/ or build/gen with no oracle dependency.
WEB_RUNTIME_SYMBOLS := __funcs_on_exit __wasm_call_ctors _emscripten_stack_alloc \
  _emscripten_stack_restore emscripten_stack_get_current fflush
# A main module also exports what Emscripten's dynamic loader calls, and memcmp, which
# the game module imports.
WEB_LOADER_SYMBOLS := __dl_seterr _emscripten_find_dylib calloc emscripten_get_sbrk_ptr \
  setThrew memcmp

web-check-objects: web-build
	tools/check_game_objects.sh \
	  --binary $(WEB_WASM) $(WEB_OBJS) \
	  --object-root $(WEB_OBJDIR)/gen/=$(BUILD)/gen/ \
	  --object-root $(WEB_OBJDIR)/= \
	  --source-tree src \
	  --source-tree $(BUILD)/gen \
	  --nm tests/web/llvm-nm.sh \
	  $(foreach symbol,$(WEB_RUNTIME_SYMBOLS),--allow-symbol $(symbol)) \
	  $(foreach symbol,$(GAME_SHARED_SYMBOLS),--shared-symbol $(symbol)) \
	  $(foreach object,$(GAME_ORACLE_CORE_OBJS),--oracle-object $(object))
	tools/check_game_objects.sh \
	  --binary $(WEB_BROWSER_WASM) $(WEB_BROWSER_OBJS) \
	  --object-root $(WEB_SIDE_OBJDIR)/site-gen/=$(BUILD)/site-gen/ \
	  --object-root $(WEB_SIDE_OBJDIR)/= \
	  --source-tree src \
	  --source-tree $(BUILD)/site-gen \
	  --nm tests/web/llvm-nm.sh \
	  $(foreach symbol,$(WEB_RUNTIME_SYMBOLS) $(WEB_LOADER_SYMBOLS),--allow-symbol $(symbol)) \
	  $(foreach symbol,$(GAME_SHARED_SYMBOLS),--shared-symbol $(symbol)) \
	  $(foreach object,$(GAME_ORACLE_CORE_OBJS),--oracle-object $(object))

# Same reason as the -include at the end of mk/game.mk: the -MMD files list every header an
# object really read, so a struct cpu layout change rebuilds the web objects compiled against it.
-include $(wildcard $(sort $(WEB_OBJS:.o=.d) $(WEB_BROWSER_OBJS:.o=.d)))

$(WEB_SITE_CYCLES): $(RUST_SOURCES)
	@mkdir -p $(dir $@)
	cd $(RUST_DIR) && cargo build --release --locked -j4 --bin ristar-opcode-cycles
	$(RUST_RELEASE)/ristar-opcode-cycles > $@

$(WEB_SIDE_OBJDIR)/site-gen/%.o: $(BUILD)/site-gen/%.c
	@mkdir -p $(dir $@)
	$(WEB_EMCC) $(WEB_SIDE_CFLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

# The folder to host. It needs neither the ROM nor a translation.
web-site: $(WEB_SITE)

check-web-site: web-build
	@cmp $(WEB_SITE_CYCLES) $(BUILD)/gen/gen_cycles.c || \
	  { echo "FAIL: check-web-site the opcode timing table differs from build/gen"; exit 1; }
	@python3 tests/web/check_web_site.py $(WEB_SITE_DIR)

check-web-exact: web-build
	@python3 tests/web/check_web_exact.py

check-web-exact-control: web-build
	@python3 tests/web/check_web_exact.py --control
