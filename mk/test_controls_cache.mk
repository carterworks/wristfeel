.PHONY: check-capture-cache-controls check-pin-controls

check-capture-cache-controls: rom-check $(HEADLESS_BIN) $(ORACLE)/refemu
	@bash tests/infra/controls_cache.sh

check-pin-controls: rom-check
	@bash tests/infra/controls_pin.sh
