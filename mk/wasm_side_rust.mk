# The game side module built by the Rust emitter (translator/wasm-emit) instead of emcc
# (docs/notes/wasm_output.md, tracks L and E). The emitter lowers the same C the emcc
# side module is compiled from: build/gen without gen_cycles.c, which stays in the main
# module, plus the Z80 driver.
RUST_WASM_EMIT := $(RUST_RELEASE)/ristar-wasm-emit
# One stamp, like RUST_STAMP: cargo leaves the binary's time alone when nothing changed.
RUST_WASM_EMIT_STAMP := $(RUST_RELEASE)/.wasm-emit-stamp
WEB_SIDE_RUST_GAME := $(BUILD)/web-side-rust/ristar-game.wasm

$(RUST_WASM_EMIT_STAMP): $(RUST_SOURCES) mk/wasm_side_rust.mk
	cd $(RUST_DIR) && cargo build --release --locked -j4 --bin ristar-wasm-emit
	@touch $@

$(WEB_SIDE_RUST_GAME): $(WEB_SIDE_GAME_SRCS) $(GAME_HDRS) $(RUST_WASM_EMIT_STAMP)
	@mkdir -p $(dir $@)
	$(RUST_WASM_EMIT) --gen $(BUILD)/gen --include src/platform --exclude gen_cycles.c \
	  --unit $(BUILD)/gen/z80/z80_driver.c --out $@ --validate

.PHONY: check-web-side-rust check-web-wasm-emit check-web-wasm-emit-rom-free

# check-web-side-emcc with this module in place of emcc's; like it, this reads the native
# build/ristar-headless as the reference and never rebuilds it.
check-web-side-rust: web-side-build
	@python3 tests/translator/check_web_side_rust.py $(WEB_SIDE_RUST_GAME)

# The emitter against emcc on the same C, function by function from random states: a
# crafted image of random 68000 code, then the game (tests/translator/check_wasm_emit.py).
check-web-wasm-emit: rom-check
	@python3 tests/translator/check_wasm_emit.py

check-web-wasm-emit-rom-free:
	@python3 tests/translator/check_wasm_emit.py --no-rom
