REF_PICTURES_FLOORS := tests/ref_pictures/floors.txt
TEST_RENDER_SPRITES := $(BUILD)/tests/test_render_sprites

.PHONY: check-ref-pictures check-platform-render

# oracle/trace.mk sets a default MOVIE, so only a command-line MOVIE limits the run.
# Runs the game and the reference on every movie in the floors file with every frame
# written, so it needs about 6 GB of scratch space for the longest movie; the frames
# are deleted after each movie.
check-ref-pictures: $(HEADLESS_BIN) $(ORACLE)/refemu $(REF_PICTURES_FLOORS)
	@python3 tools/ref_pictures.py --game $(HEADLESS_BIN) --reference $(ORACLE)/refemu \
	  --rom $(ROM) --floors $(REF_PICTURES_FLOORS) --work $(BUILD)/check-ref-pictures \
	  $(if $(filter command line,$(origin MOVIE)),--movie $(MOVIE))

$(TEST_RENDER_SPRITES): tests/platform/test_render_sprites.c src/platform/vdp_render.c src/platform/vdp.h
	@mkdir -p $(BUILD)/tests
	$(CC) -O1 -g -Wall -Wextra -Isrc/platform -o $@ tests/platform/test_render_sprites.c \
	  src/platform/vdp_render.c

check-platform-render: $(TEST_RENDER_SPRITES)
	@$(TEST_RENDER_SPRITES)
