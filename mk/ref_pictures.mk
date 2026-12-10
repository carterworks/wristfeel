# floors.txt is the strict table, measured in the z80-held test configuration;
# floors_sound.txt is the game as played (docs/notes/sound_wiring.md, "Two configurations").
REF_PICTURES_FLOORS := tests/ref_pictures/floors.txt
REF_PICTURES_FLOORS_SOUND := tests/ref_pictures/floors_sound.txt
TEST_RENDER_SPRITES := $(BUILD)/tests/test_render_sprites

.PHONY: check-ref-pictures check-platform-render

# oracle/trace.mk sets a default MOVIE, so only a command-line MOVIE limits the run;
# REF_PICTURES_CONFIG=held or =sound limits it to one configuration.
# Runs the reference and the game in each configuration on every movie with every
# frame written, so it needs about 6 GB of scratch space for the longest movie
# (the reference's frames and one game run's); the frames are deleted as it goes.
check-ref-pictures: $(HEADLESS_BIN) $(ORACLE)/refemu $(REF_PICTURES_FLOORS) $(REF_PICTURES_FLOORS_SOUND)
	@python3 tools/ref_pictures.py --game $(HEADLESS_BIN) --reference $(ORACLE)/refemu \
	  --rom $(ROM) --floors held=$(REF_PICTURES_FLOORS) --floors sound=$(REF_PICTURES_FLOORS_SOUND) \
	  --work $(BUILD)/check-ref-pictures \
	  $(if $(filter command line,$(origin MOVIE)),--movie $(MOVIE)) \
	  $(if $(REF_PICTURES_CONFIG),--config $(REF_PICTURES_CONFIG))

$(TEST_RENDER_SPRITES): tests/platform/test_render_sprites.c src/platform/vdp_render.c src/platform/vdp.h
	@mkdir -p $(BUILD)/tests
	$(CC) -O1 -g -Wall -Wextra -Isrc/platform -o $@ tests/platform/test_render_sprites.c \
	  src/platform/vdp_render.c

check-platform-render: $(TEST_RENDER_SPRITES)
	@$(TEST_RENDER_SPRITES)
