.PHONY: check-reproducible-build check-reproducible-build-control

check-reproducible-build: $(SDL_BIN) $(HEADLESS_BIN) $(TRACE_BIN) $(BUILD)/oracle/refemu $(ALL_GAME_OBJS)
	@python3 tests/infra/check_reproducible_build.py

check-reproducible-build-control:
	@python3 tests/infra/check_reproducible_build_control.py
