ifndef IN_DEV_SHELL
$(error run make through ./dev so the pinned toolchain is used)
endif

ROM := rom/ristar.md
GEN := build/gen
CARGO := build/cargo/release
JOBS ?= 4
.DEFAULT_GOAL := build
.SECONDARY:
MAKEFLAGS += --no-print-directory
.DELETE_ON_ERROR:

# The generated file list exists only after translation, so linking is a second make.
.PHONY: build decomp all link-build link-decomp link-all
build decomp all: $(GEN)/.stamp build/gen-decomp/.stamp
	@$(MAKE) -j$(JOBS) link-$@

# ---- translation ----
RUST_SOURCES := $(shell find translator tools -name '*.rs' -o -name '*.toml') translator/Cargo.lock
DB := $(wildcard db/*.txt db/z80/*) src/game/replacements.txt

$(CARGO)/.stamp: $(RUST_SOURCES)
	cd translator && cargo build --release --locked -j$(JOBS) -p ristar-translator -p ristar-dev
	@touch $@

$(ROM):
	$(error copy your own dump of Ristar (USA, Europe) to $(ROM))

TRANSLATE := $(CARGO)/ristar-translator
DEV := $(CARGO)/ristar-dev
$(GEN)/names.h build/lint/names.h: $(CARGO)/.stamp $(wildcard db/names/*.txt)
	@mkdir -p $(@D)
	$(DEV) names c > $@

$(GEN)/names.rs: $(CARGO)/.stamp $(wildcard db/names/*.txt)
	@mkdir -p $(@D)
	$(DEV) names rust > $@

$(GEN)/functions.rs: $(CARGO)/.stamp src/game/replacements.txt db/names/functions.txt
	@mkdir -p $(@D)
	$(DEV) functions > $@

$(GEN)/.stamp: $(CARGO)/.stamp $(DB) $(ROM) $(GEN)/names.h
	cd rom && sha1sum -c --quiet SHA1SUMS
	@mkdir -p $(GEN)/z80
	$(TRANSLATE) exact $(ROM) $(GEN)
	$(TRANSLATE) z80 $(ROM) $(GEN)/z80/z80_driver.c
	@touch $@

build/gen-decomp/.stamp: $(GEN)/.stamp
	$(TRANSLATE) decomp $(ROM) $(@D)
	@touch $@

# ---- native binaries ----
CC := clang
PLATFORM_SOURCES := $(wildcard src/platform/*.rs) src/platform/Cargo.toml translator/Cargo.toml translator/Cargo.lock Makefile
# Each holds all the Rust of its program.
DESKTOP := $(CARGO)/libristar_desktop.a
HEADLESS := $(CARGO)/libristar_headless.a
WINDOW_TEST := $(CARGO)/libristar_window_test.a
DECOMP_DESKTOP := $(CARGO)/libristar_decomp_desktop.a
DECOMP_HEADLESS := $(CARGO)/libristar_decomp_headless.a
HAND_RUST := $(wildcard src/game/hand/*.rs)
GAME_SOURCES := $(HAND_RUST) $(wildcard src/game/*.rs) src/game/Cargo.toml $(GEN)/names.rs $(GEN)/functions.rs

$(DESKTOP) $(HEADLESS) $(WINDOW_TEST) &: $(PLATFORM_SOURCES) $(wildcard src/window/* src/desktop/* src/headless/* tests/sdl/*.rs tests/sdl/Cargo.toml)
	cd translator && cargo build --release --locked -j$(JOBS) -p ristar-desktop -p ristar-headless -p ristar-window-test
	@touch $(DESKTOP) $(HEADLESS) $(WINDOW_TEST)

# After the others, because cargo locks out a second cargo and both would build the platform.
$(DECOMP_DESKTOP) $(DECOMP_HEADLESS) &: $(DESKTOP) $(HEADLESS) $(GAME_SOURCES) $(wildcard src/decomp-desktop/* src/decomp-headless/*)
	cd translator && cargo build --release --locked -j$(JOBS) -p ristar-decomp-desktop -p ristar-decomp-headless
	@touch $(DECOMP_DESKTOP) $(DECOMP_HEADLESS)

GAME_CFLAGS := -O2 -g -Wall -Wextra -Wno-unused-label -Wno-unused-variable \
  -Wno-unused-but-set-variable -Isrc/platform -I$(GEN)
HAND_SRCS := $(wildcard src/game/hand/*.c)
objects = $(patsubst %.c,build/obj/%.o,$(1))

EXACT := $(call objects,$(wildcard $(GEN)/gen_*.c) $(GEN)/z80/z80_driver.c $(GEN)/defer_set.c)
DECOMP := $(call objects,$(wildcard build/gen-decomp/gen_*.c) $(GEN)/z80/z80_driver.c $(GEN)/defer_set.c $(HAND_SRCS))
# The original code, but interruptible only where the hand-written functions are: what they must equal.
REFERENCE := $(filter-out %/defer_set.o,$(EXACT)) build/obj/build/gen-decomp/defer_set.o

build/obj/build/gen-decomp/%.o: GAME_CFLAGS := $(subst -I$(GEN),-Ibuild/gen-decomp -I$(GEN),$(GAME_CFLAGS))

build/obj/%.o: %.c Makefile
	@mkdir -p $(@D)
	@echo CC $<
	@$(CC) $(GAME_CFLAGS) -MMD -MP -c $< -o $@

build/ristar: $(EXACT) $(DESKTOP)
build/ristar-headless: $(EXACT) $(HEADLESS)
build/ristar-decomp: $(DECOMP) $(DECOMP_DESKTOP)
build/ristar-decomp-headless: $(DECOMP) $(DECOMP_HEADLESS)
build/ristar-reference: $(REFERENCE) $(HEADLESS)
build/tests/ristar-sdl: $(EXACT) $(WINDOW_TEST)
build/ristar build/ristar-decomp build/tests/ristar-sdl: LIBS = $(shell pkg-config --libs sdl2)
build/tests/ristar-sdl: LIBS += -Wl,--wrap=SDL_SetWindowFullscreen
build/ristar build/ristar-headless build/ristar-decomp build/ristar-decomp-headless build/ristar-reference build/tests/ristar-sdl:
	@mkdir -p $(@D)
	@echo LINK $@
	@$(CC) -g $(filter %.o,$^) $(filter %.a,$^) $(LIBS) -lm -o $@

link-build: build/ristar build/ristar-headless
link-decomp: build/ristar-decomp build/ristar-decomp-headless
link-all: link-build link-decomp build/ristar-reference

-include $(shell find build/obj -name '*.d' 2>/dev/null)

# ---- web page (build/site): built without the ROM ----
SITE := build/site
SITE_FILES := $(addprefix $(SITE)/,$(notdir $(wildcard web/*)))
WASM_CARGO := build/cargo/wasm32-unknown-unknown/release
# The remapped prefixes keep the builder's home directory out of the published files.
CARGO_WASM = cd translator && CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS="\
  --remap-path-prefix=$(or $(CARGO_HOME),$(HOME)/.cargo)=/cargo --remap-path-prefix=$(CURDIR)=/ristar" \
  cargo build --release --locked -j$(JOBS) --lib --target wasm32-unknown-unknown

.PHONY: web-site web-serve
web-site: $(SITE_FILES) $(SITE)/ristar-platform.wasm $(SITE)/version.js $(SITE)/licenses.txt

web-serve: web-site
	$(DEV) serve

# The game module is loaded into the platform's table and calls memcmp.
$(SITE)/ristar-platform.wasm: $(PLATFORM_SOURCES)
	@mkdir -p $(@D)
	$(subst cargo build,cargo rustc,$(CARGO_WASM)) -p ristar-platform --crate-type cdylib -- \
	  -C link-args="--export-table --growable-table --export=memcmp"
	cp $(WASM_CARGO)/ristar_platform.wasm $@

$(SITE)/ristar-translator.wasm: $(RUST_SOURCES) $(DB) $(wildcard src/platform/*.h)
	@mkdir -p $(@D)
	$(CARGO_WASM) -p ristar-translator
	cp $(WASM_CARGO)/ristar_translator.wasm $@

$(SITE)/version.js: $(SITE)/ristar-translator.wasm
	printf 'self.RISTAR_TRANSLATOR_ID = "%s";\n' "$$(sha256sum $< | cut -c1-16)" > $@

$(SITE)/licenses.txt: $(CARGO)/.stamp
	@mkdir -p $(@D)
	$(DEV) notices > $@

$(SITE_FILES): $(SITE)/%: web/%
	@mkdir -p $(@D)
	cp $< $@

# ---- checks ----
.PHONY: test lint lint-rust lint-hand lint-text format test-movies test-sdl test-web rom-leaks movies-record verify next sync-points trap-to-db clean
test:
	@$(MAKE) all web-site
	@timeout 20m $(MAKE) -k -j$(JOBS) --output-sync=target lint test-movies rom-leaks
# These two play in real time, so nothing heavy may run beside them.
	@timeout 20m $(MAKE) -k -j$(JOBS) --output-sync=target test-sdl test-web
	@echo "PASS: test"

# ALL=1 replays every movie instead of the short ones.
test-movies: all
	$(DEV) movies $(if $(ALL),--all)

# Only for a new movie: what the exact build plays never changes.
movies-record: build
	$(DEV) movies --record

# Needs no ROM: GitHub runs it on every pull request.
C_FILES = $(shell git ls-files 'src/*.[ch]')
lint:
	@$(MAKE) -k -j$(JOBS) --output-sync=target lint-rust lint-hand lint-text

lint-rust: $(GEN)/names.rs $(GEN)/functions.rs
	rustfmt --edition 2024 --check $(HAND_RUST)
	cd translator && cargo fmt --all --check && cargo clippy --release --locked --workspace -- -D warnings && \
	  cargo clippy --release --locked -p ristar-platform --target wasm32-unknown-unknown -- -D warnings

lint-hand: build/lint/names.h
	tests/hand.sh

lint-text: $(CARGO)/.stamp
	@clang-format --dry-run -Werror $(C_FILES)
	ast-grep test -c tests/ast-grep/sgconfig.yml --skip-snapshot-tests
	ast-grep scan -c tests/ast-grep/sgconfig.yml --report-style short src tests web
	$(DEV) limits

format:
	cd translator && cargo fmt --all
	rustfmt --edition 2024 $(HAND_RUST)
	@clang-format -i $(C_FILES)

test-sdl: all
	@$(MAKE) build/tests/ristar-sdl
	tests/sdl/check.sh

test-web: build web-site
	tests/web/check.sh

rom-leaks: web-site
	$(DEV) rom-leaks

# FN="ADDR ..." or FN=all; without it, the hand-written files git sees as changed.
verify: $(GEN)/.stamp $(GEN)/names.rs
	GAME_CFLAGS='$(GAME_CFLAGS)' $(DEV) verify $(if $(STATES),--states $(STATES)) $(FN)

next: $(CARGO)/.stamp
	$(DEV) next $(or $(LIMIT),20)

sync-points: $(CARGO)/.stamp
	$(DEV) sync-points $(FN)

# REPORT is the file the game wrote when it stopped at a trap.
trap-to-db: $(CARGO)/.stamp
	$(DEV) trap-to-db $(REPORT)

clean:
	rm -rf build
