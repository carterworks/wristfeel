# The translator the web page runs on the player's ROM (translator/game-module compiled to
# WebAssembly; docs/notes/wasm_output.md). It is ROM-free, so the page can serve it.
WEB_TRANSLATOR_WASM := $(BUILD)/cargo/wasm32-unknown-unknown/release/game_module.wasm
WEB_TRANSLATOR := $(BUILD)/web-translator/ristar-translator.wasm
# The database and headers the crate embeds.
WEB_TRANSLATOR_EMBEDS := $(addprefix db/,entries.txt indirect.txt indirect_sites.txt names.json \
  ramcode.txt z80/image.txt z80/entries.txt z80/selfmod.txt) src/game/replacements.txt \
  $(addprefix src/platform/,m68k.h bus.h z80.h)

# Panic messages name source files of the crates by their path in the builder's home
# directory. Without that the page's translator is the same file wherever it is built.
WEB_TRANSLATOR_RUSTFLAGS = --remap-path-prefix=$(or $(CARGO_HOME),$(HOME)/.cargo)=/cargo

$(WEB_TRANSLATOR): $(RUST_SOURCES) $(WEB_TRANSLATOR_EMBEDS) mk/web_translator.mk
	@mkdir -p $(dir $@)
	cd $(RUST_DIR) && CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS="$(WEB_TRANSLATOR_RUSTFLAGS)" \
	  cargo build --release --locked -j4 -p game-module --lib \
	  --target wasm32-unknown-unknown
	cp $(WEB_TRANSLATOR_WASM) $@

.PHONY: web-translator check-web-translator

web-translator: $(WEB_TRANSLATOR)

check-web-translator: web-side-build
	@python3 tests/translator/check_web_translator.py $(WEB_TRANSLATOR) $(WEB_SIDE_RUST_GAME)
