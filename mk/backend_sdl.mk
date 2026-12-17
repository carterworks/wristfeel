TEST_BACKEND_SDL := $(BUILD)/tests/test_backend_sdl
SDL2_CFLAGS := $(shell pkg-config --cflags sdl2)
SDL2_LIBS := $(shell pkg-config --libs sdl2)
BACKEND_SDL_HDRS := $(wildcard src/platform/*.h)

$(TEST_BACKEND_SDL): tests/platform/test_backend_sdl.c src/platform/backend_sdl.c $(BACKEND_SDL_HDRS)
	@mkdir -p $(BUILD)/tests
	$(CC) -O1 -g -Wall -Wextra -Isrc/platform $(SDL2_CFLAGS) -o $@ \
	      tests/platform/test_backend_sdl.c src/platform/backend_sdl.c $(SDL2_LIBS)

.PHONY: check-backend-sdl
check-backend-sdl: $(TEST_BACKEND_SDL)
	@SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy python3 tools/slot_pool.py exclusive check-backend-sdl -- \
	  tests/sdl/without_devices.sh $(TEST_BACKEND_SDL)
