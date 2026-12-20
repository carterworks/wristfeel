RUST_DIR := translator
RUST_RELEASE := $(BUILD)/cargo/release
RUST_TRANSLATE := $(RUST_RELEASE)/ristar-translate
RUST_Z80_TRANSLATE := $(RUST_RELEASE)/ristar-z80-translate
RUST_RAMCODE := $(RUST_RELEASE)/ristar-ramcode
RUST_BINARIES := $(RUST_TRANSLATE) $(RUST_Z80_TRANSLATE) $(RUST_RAMCODE)
RUST_SOURCES := $(shell find $(RUST_DIR) -name '*.rs' -o -name Cargo.toml -o -name config.toml) \
  $(RUST_DIR)/Cargo.lock

# One cargo run builds all three; the stamp keeps make from starting it three times.
RUST_STAMP := $(RUST_RELEASE)/.translator-stamp

$(RUST_STAMP): $(RUST_SOURCES) mk/translator.mk
	cd $(RUST_DIR) && cargo build --release --locked -j4 \
	  --bin ristar-translate --bin ristar-z80-translate --bin ristar-ramcode
	@touch $@

$(RUST_BINARIES): $(RUST_STAMP)

.PHONY: translator check-rust-cargo check-rust-m68k-core check-rust-m68k-emit \
  check-rust-m68k-analysis check-rust-z80 check-rust-ramcode check-rust-translate

translator: $(RUST_STAMP)

check-rust-cargo:
	@cd $(RUST_DIR) && cargo fmt --all --check \
	  && cargo clippy --workspace --all-targets --locked -j4 -- -D warnings \
	  && RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked -j4 \
	  && cargo test --workspace --locked -j4 \
	  && cargo check --workspace --lib --locked -j4 --target wasm32-unknown-unknown \
	  || { echo "FAIL: check-rust-cargo"; exit 1; }
	@echo "PASS: check-rust-cargo"

check-rust-m68k-core: $(ROM) $(BUILD)/gen/ramcode_ff9000.bin
	@python3 tests/translator/check_m68k_core.py

check-rust-m68k-emit: $(ROM) $(BUILD)/gen/ramcode_ff9000.bin
	@python3 tests/translator/check_m68k_emit.py

check-rust-m68k-analysis: $(ROM) $(BUILD)/gen/ramcode_ff9000.bin
	@python3 tests/translator/check_m68k_analysis.py

check-rust-z80: $(ROM)
	@python3 tests/translator/check_z80.py

check-rust-ramcode: $(ROM)
	@python3 tests/translator/check_ramcode.py

check-rust-translate: $(ROM) $(BUILD)/gen/ramcode_ff9000.bin
	@python3 tests/translator/check_translate.py
