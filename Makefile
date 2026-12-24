ifndef IN_DEV_SHELL
$(error run make through ./dev so the pinned toolchain is used)
endif

ROM := rom/ristar.md
GEN := build/gen
JOBS ?= 4
.DEFAULT_GOAL := build
.SECONDARY:
MAKEFLAGS += --no-print-directory
.DELETE_ON_ERROR:

# The generated file list exists only after translation, so linking is a second make.
.PHONY: build decomp headless all link-build link-decomp link-headless link-all
build decomp headless all: $(GEN)/.stamp build/gen-decomp/.stamp
	@$(MAKE) -j$(JOBS) link-$@

# ---- translation ----
blood_sources = $(shell find $(1) -type f -name '*.blood' -not -path '*/.blood/*') $(wildcard $(firstword $(subst /, ,$(1)))/package.lock)
DB := $(wildcard db/*.txt db/z80/*) src/game/replacements.txt
TRANSLATE := build/ristar-translator
DEV := build/ristar-dev
# Blood checks the whole workspace, so these are there before any program in it is built.
NAMES := src/game/generated/names.blood src/game/generated/functions.blood
export BLOOD_JOBS ?= $(JOBS)
# A second build in the same workspace would cancel the first.
BLOOD := flock $(CURDIR)/build/.blood-lock blood
# On a machine that has not built this before, the packages of the lock file are not there yet.
FETCH := $(BLOOD) pkg fetch >/dev/null
BLOOD_BUILD := $(BLOOD) build

$(TRANSLATE): $(call blood_sources,tools/translator tools/code) tools/workspace.blood
	@mkdir -p $(@D)
	cd tools && $(FETCH) && $(BLOOD_BUILD) translator.main -o ../$@

$(DEV): $(call blood_sources,tools) tools/workspace.blood
	@mkdir -p $(@D)
	cd tools && $(FETCH) && $(BLOOD_BUILD) dev.main -o ../$@

$(ROM):
	$(error copy your own dump of Ristar (USA, Europe) to $(ROM))

src/game/generated/names.blood: $(DEV) $(wildcard db/names/*.txt)
src/game/generated/functions.blood: $(DEV) src/game/replacements.txt src/game/signatures.txt db/names/functions.txt \
    $(wildcard src/game/hand/*.blood)
# An unchanged file keeps its age, so that the games are not built again. The checks run several makes at once,
# so each writes a file of its own first.
src/game/generated/%.blood:
	@mkdir -p $(@D)
	$(DEV) $* > $@.$$$$ && if cmp -s $@.$$$$ $@; then rm $@.$$$$; else mv $@.$$$$ $@; fi

$(GEN)/.stamp: $(TRANSLATE) $(DB) $(ROM)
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
# The game's own code is a small part of each frame: with -O2 a frame takes 5% less time, but the build two minutes more.
GAME_CFLAGS := -O0 -g -Wall -Wextra -Wno-unused-label -Wno-unused-variable \
  -Wno-unused-but-set-variable -I$(GEN)
objects = $(patsubst %.c,build/obj/%.o,$(1))

EXACT := $(call objects,$(wildcard $(GEN)/*.c) $(GEN)/z80/z80_driver.c)
DECOMP := $(call objects,$(wildcard build/gen-decomp/*.c) $(GEN)/z80/z80_driver.c)
# The original code, but interruptible only where the hand-written functions are: what they must equal.
REFERENCE := $(filter-out %/defer_set.o,$(EXACT)) build/obj/build/gen-decomp/defer_set.o

build/obj/build/gen-decomp/%.o: GAME_CFLAGS := $(subst -I$(GEN),-Ibuild/gen-decomp -I$(GEN),$(GAME_CFLAGS))

build/obj/%.o: %.c Makefile
	@mkdir -p $(@D)
	@echo CC $<
	@$(CC) $(GAME_CFLAGS) -MMD -MP -c $< -o $@

build/lib/exact/libgame.a: $(EXACT)
build/lib/decomp/libgame.a: $(DECOMP)
build/lib/reference/libgame.a: $(REFERENCE)
build/lib/%/libgame.a:
	@mkdir -p $(@D)
	@rm -f $@
	@llvm-ar rcs $@ $^

LINUX := build/linux
PROGRAMS := $(addprefix build/,ristar linux/ristar ristar-headless ristar-reference ristar-decomp ristar-decomp-headless tests/ristar-sdl)
build/ristar $(LINUX)/ristar: ENTRY := desktop
build/ristar-headless build/ristar-reference: ENTRY := headless
build/ristar-decomp: ENTRY := decomp_desktop
build/ristar-decomp-headless: ENTRY := decomp_headless
build/tests/ristar-sdl: ENTRY := window_test
build/ristar $(LINUX)/ristar build/ristar-headless build/tests/ristar-sdl: build/lib/exact/libgame.a
build/ristar-reference: build/lib/reference/libgame.a
build/ristar-decomp build/ristar-decomp-headless: build/lib/decomp/libgame.a \
  $(call blood_sources,src/game src/decomp_headless src/decomp_desktop) $(NAMES)

# Blood does not notice a changed libgame.a, so the old program goes first.
$(PROGRAMS): $(call blood_sources,src/platform src/player src/native src/window src/headless src/desktop src/window_test) src/workspace.blood | $(NAMES)
	@mkdir -p $(@D)
	@rm -f $@
	cd src && $(FETCH) && LIBRARY_PATH=$(CURDIR)/$(dir $(filter %/libgame.a,$^)) $(TOOLCHAIN) $(BLOOD_BUILD) $(ENTRY).main -o ../$@

link-build: build/ristar build/ristar-headless
link-decomp: build/ristar-decomp build/ristar-decomp-headless
link-headless: $(addprefix build/,ristar-headless ristar-decomp-headless ristar-reference)
link-all: link-build link-decomp build/ristar-reference

# ---- the download for Linux: the built game and the launcher, for people who have only a ROM ----
LINUX_DOWNLOAD := build/ristar-linux-x86_64.tar.gz
# What it takes from the player's system: glibc, and what every desktop has. The graphics driver brings Vulkan.
LINUX_SYSTEM := ld-linux-x86-64.so.2 libc.so.6 libdl.so.2 libgcc_s.so.1 libm.so.6 libpthread.so.0 \
  libdbus-1.so.3 libfontconfig.so.1 libfreetype.so.6 libharfbuzz.so.0 libvulkan.so.1 libwayland-client.so.0 \
  libxcb-randr.so.0 libxcb.so.1 libxkbcommon.so.0
LINUX_BINARIES := Ristar $(addprefix lib/,ristar $(notdir $(LINUX_LIBRARIES)))
LINUX_FILES := $(addprefix Ristar/,$(LINUX_BINARIES) LICENSE licenses.txt)
# Private, because the programs that build these run here.
$(LINUX)/%: private TOOLCHAIN := BLOOD_CC=$(LINUX_CC) BLOOD_CPU=generic BLOOD_NO_RELR=1

$(LINUX)/ristar-launcher: $(call blood_sources,src/launcher src/launcher_desktop src/player) src/workspace.blood src/package.lock | $(NAMES)
	@mkdir -p $(@D)
	cd src && $(FETCH) && $(TOOLCHAIN) $(BLOOD_BUILD) launcher_desktop.main -o ../$@

.PHONY: linux-download link-linux-download
linux-download: $(GEN)/.stamp
	@$(MAKE) -j$(JOBS) link-linux-download

link-linux-download: $(LINUX)/ristar $(LINUX)/ristar-launcher $(DEV)
	mkdir -p $(LINUX)/Ristar/lib
	llvm-strip $(LINUX)/ristar-launcher -o $(LINUX)/Ristar/Ristar
	llvm-strip $(LINUX)/ristar -o $(LINUX)/Ristar/lib/ristar
	install -m755 $(LINUX_LIBRARIES) $(LINUX)/Ristar/lib
	install -m644 LICENSE $(LINUX)/Ristar
	{ $(DEV) notices download && cat $(LINUX_NOTICES); } > $(LINUX)/Ristar/licenses.txt
	@missing=$$(cd $(LINUX)/Ristar && llvm-readelf --needed-libs $(LINUX_BINARIES) | sed -n 's/^  //p' | sort -u \
	  | grep -vxF $(addprefix -e ,$(LINUX_SYSTEM) $(notdir $(LINUX_LIBRARIES)))); \
	  [ -z "$$missing" ] || { echo "neither the download nor every Linux has" $$missing; exit 1; }
	@! grep -lF /nix/store $(addprefix $(LINUX)/Ristar/,Ristar lib/ristar) || { echo "a program for players needs Nix"; exit 1; }
	@! (cd $(LINUX)/Ristar && llvm-readelf -dV $(LINUX_BINARIES)) | grep -oE "\(RELR\)|GLIBC_2\.(3[5-9]|[4-9][0-9])" || { echo "a program for players needs a glibc newer than 2.34"; exit 1; }
	tar --sort=name --owner=0 --group=0 --numeric-owner --mtime=@$$(git log -1 --format=%ct) \
	  -C $(LINUX) -czf $(LINUX_DOWNLOAD) $(LINUX_FILES)

-include $(shell find build/obj -name '*.d' 2>/dev/null)

# ---- web page (build/site): built without the ROM ----
SITE := build/site
SITE_FILES := $(addprefix $(SITE)/,$(notdir $(wildcard web/*)))
# What Blood's `ui.web` needs beside the program.
TOOLKIT := $(BLOOD_PKG_OFFICIAL_REPO)/pkg/ui/web/js
TOOLKIT_FILES := $(addprefix $(SITE)/ui/,abi.js editor.js host.js render.js trap.js window.js)
WASM_BUILD := $(BLOOD_BUILD) --emit cdylib --target wasm32-unknown-unknown

.PHONY: web-site web-serve
web-site: $(SITE_FILES) $(SITE)/launcher.wasm $(TOOLKIT_FILES) \
  $(addprefix $(SITE)/ristar-,platform.wasm translator.wasm database.txt) $(SITE)/version.js $(SITE)/licenses.txt

web-serve: web-site
	$(DEV) serve

# Without SIMD the page plays a tenth faster: V8 is slow at the mixer's 64-bit products in vectors.
$(SITE)/ristar-platform.wasm: $(call blood_sources,src/web src/platform) src/workspace.blood src/web/link.sh | $(NAMES)
	@mkdir -p $(@D)
	cd src && $(FETCH) && BLOOD_WASM_LD=$(CURDIR)/src/web/link.sh BLOOD_CPU=-mno-simd128 $(WASM_BUILD) web -o ../$@

$(SITE)/ristar-translator.wasm: $(call blood_sources,tools/translator_web tools/translator tools/code) tools/workspace.blood
	@mkdir -p $(@D)
	cd tools && $(FETCH) && $(WASM_BUILD) translator_web -o ../$@

# Each file's name and text, both ended by a zero.
$(SITE)/ristar-database.txt: $(DB)
	@mkdir -p $(@D)
	for file in $^; do printf '%s\0' $$file; cat $$file; printf '\0'; done > $@

$(SITE)/version.js: $(SITE)/ristar-translator.wasm $(SITE)/ristar-database.txt
	printf 'self.RISTAR_TRANSLATOR_ID = "%s";\n' "$$(cat $^ | sha256sum | cut -c1-16)" > $@

$(SITE)/licenses.txt: $(DEV)
	@mkdir -p $(@D)
	$(DEV) notices page > $@

$(SITE)/launcher.wasm: $(call blood_sources,src/launcher src/launcher_web) src/workspace.blood src/package.lock | $(NAMES)
	@mkdir -p $(@D)
	cd src && $(FETCH) && $(WASM_BUILD) launcher_web.open_surface -o ../$@

$(TOOLKIT_FILES): $(SITE)/ui/%: $(TOOLKIT)/%
	@mkdir -p $(@D)
	install -m644 $< $@

$(SITE_FILES): $(SITE)/%: web/%
	@mkdir -p $(@D)
	cp $< $@

# ---- checks ----
.PHONY: test lint lint-blood lint-text test-blood test-movies test-speed test-signatures test-sdl test-web rom-leaks movies-record speed-record verify next draft sync-points trap-to-db clean
test:
	@$(MAKE) all web-site linux-download
	@timeout 20m $(MAKE) -k -j$(JOBS) --output-sync=target lint test-blood test-movies test-speed test-signatures rom-leaks
# These two play in real time, so nothing heavy may run beside them.
	@timeout 20m $(MAKE) -k -j$(JOBS) --output-sync=target test-sdl test-web
	@echo "PASS: test"

# ALL=1 replays every movie instead of the short ones.
test-movies: headless
	$(DEV) movies $(if $(ALL),--all)

# Only for a new movie: what the exact build plays never changes.
movies-record: build
	$(DEV) movies --record

test-speed: build
	$(DEV) speed

test-signatures: $(DEV)
	$(DEV) signatures

# After a change that is worth more work for each frame, or a new compiler.
speed-record: build
	$(DEV) speed --record

# Needs no ROM: GitHub runs it on every pull request.
lint:
	@$(MAKE) -k -j$(JOBS) --output-sync=target lint-blood lint-text

lint-blood: $(NAMES)
	cd tools && $(FETCH) && $(BLOOD) check && $(BLOOD) lint
	cd src && $(FETCH) && $(BLOOD) check && $(BLOOD) lint

test-blood: $(NAMES)
	cd tools && $(FETCH) && $(BLOOD) test
	cd src && $(FETCH) && $(BLOOD) test

lint-text: $(DEV)
	ast-grep test -c tests/ast-grep/sgconfig.yml --skip-snapshot-tests
	ast-grep scan -c tests/ast-grep/sgconfig.yml --report-style short src tests web
	$(DEV) hand-rules
	$(DEV) limits

test-sdl: all
	@$(MAKE) build/tests/ristar-sdl
	$(DEV) test-sdl

test-web: build web-site
	$(DEV) test-web

rom-leaks: web-site linux-download
	$(DEV) rom-leaks

# FN="ADDR ..." or FN=all; without it, the hand-written files git sees as changed.
verify: $(DEV) $(ROM)
	$(DEV) verify $(if $(STATES),--states $(STATES)) $(FN)

next: $(DEV) $(ROM)
	$(DEV) next $(or $(LIMIT),20)

draft: $(DEV) $(ROM)
	$(DEV) draft $(FN)

sync-points: $(DEV) $(ROM)
	$(DEV) sync-points $(FN)

# REPORT is the file the game wrote when it stopped at a trap.
trap-to-db: $(DEV)
	$(DEV) trap-to-db $(REPORT)

clean:
	rm -rf build src/game/generated
