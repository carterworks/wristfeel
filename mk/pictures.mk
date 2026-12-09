# oracle/trace.mk also has MOVIE ?=, so only a command-line MOVIE is taken here.
PICTURES_MOVIE := $(if $(filter command line,$(origin MOVIE)),$(MOVIE),level1)

PICTURES := $(BUILD)/pictures
PICTURE_BIN := $(PICTURES)/bin
PICTURE_RUN := $(PICTURES)/runs/$(PICTURES_MOVIE)
PICTURE_OUT := $(PICTURES)/$(PICTURES_MOVIE)
PICTURE_FRAMES = $(shell frames=$$(awk '/frames:/ { print $$3; exit }' movies/$(PICTURES_MOVIE).txt); echo $${frames:-3000})

.PHONY: pictures pictures-bin

# The copies are a snapshot of the binaries the reported pictures were made with.
# Delete build/pictures/bin to take a new snapshot.
pictures-bin:
	@mkdir -p $(PICTURE_BIN)
	@for pair in "$(BUILD)/ristar-headless:ristar-headless" "$(BUILD)/oracle/rig:rig" \
	    "$(BUILD)/oracle/refemu:refemu" "$(BUILD)/oracle/musashi_cycles.bin:musashi_cycles.bin"; do \
	  source=$${pair%%:*}; target=$(PICTURE_BIN)/$${pair##*:}; \
	  if [ ! -e "$$target" ]; then cp "$$source" "$$target"; fi; \
	done

$(PICTURE_RUN)/game/hashes.txt: movies/$(PICTURES_MOVIE).txt | pictures-bin
	@mkdir -p $(PICTURE_RUN)/game
	$(PICTURE_BIN)/ristar-headless --rom $(ROM) --movie $< --frames $(PICTURE_FRAMES) \
	  --frame-every 1 --out $(PICTURE_RUN)/game

$(PICTURE_RUN)/ref/hashes.txt: movies/$(PICTURES_MOVIE).txt | pictures-bin
	@mkdir -p $(PICTURE_RUN)/ref
	$(PICTURE_BIN)/refemu --rom $(ROM) --movie $< --frames $(PICTURE_FRAMES) \
	  --frame-every 1 --out $(PICTURE_RUN)/ref

$(PICTURE_RUN)/rig/hashes.txt: movies/$(PICTURES_MOVIE).txt | pictures-bin
	@mkdir -p $(PICTURE_RUN)/rig
	$(PICTURE_BIN)/rig --cycles $(PICTURE_BIN)/musashi_cycles.bin --rom $(ROM) \
	  --movie $< --frames $(PICTURE_FRAMES) --out $(PICTURE_RUN)/rig

pictures: pictures-bin $(PICTURE_RUN)/game/hashes.txt $(PICTURE_RUN)/ref/hashes.txt $(PICTURE_RUN)/rig/hashes.txt
	@mkdir -p $(PICTURE_OUT)
	@for pair in "game ref" "game rig"; do \
	  set -- $$pair; ours=$(PICTURE_RUN)/$$1; other=$(PICTURE_RUN)/$$2; \
	  log=$(PICTURE_OUT)/compare_$$1_$$2.txt; \
	  if [ "$$2" = rig ]; then require="--require fb,ram,vram,cram,vsram,regs"; else require=""; fi; \
	  if ! python3 tools/compare_runs.py $$ours $$other $$require \
	      --name $$1-$$2-$(PICTURES_MOVIE) > $$log 2>&1; then cat $$log; exit 1; fi; \
	  cat $$log; \
	done
	python3 tools/frame_pictures.py all --name $(PICTURES_MOVIE) \
	  --ours $(PICTURE_RUN)/game --reference $(PICTURE_RUN)/ref \
	  --out $(PICTURE_OUT) --root $(PICTURES)
	@echo "PASS: pictures movie=$(PICTURES_MOVIE) frames=$(PICTURE_FRAMES)"
