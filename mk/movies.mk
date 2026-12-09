# Input movies and their light check.  The Makefile includes mk/*.mk by wildcard,
# so this file is picked up without an include line.  MOVIE is deliberately not
# set here: oracle/trace.mk and mk/pictures.mk own that variable.
MOVIES_ALL := $(patsubst movies/%.txt,%,$(filter-out %.script.txt,$(wildcard movies/*.txt)))
MOVIES_DIR := $(BUILD)/movies
MOVIES_BIN_DIR := $(MOVIES_DIR)/bin
MOVIES_RUN := $(MOVIES_DIR)/runs
MOVIES_COVERAGE := $(MOVIES_DIR)/coverage
MOVIES_CHECK_FRAMES := 600

MOVIES_GAME := $(if $(wildcard $(MOVIES_BIN_DIR)/ristar-headless),$(MOVIES_BIN_DIR)/ristar-headless,$(BUILD)/ristar-headless)
MOVIES_RIG := $(if $(wildcard $(MOVIES_BIN_DIR)/rig),$(MOVIES_BIN_DIR)/rig,$(BUILD)/oracle/rig)
MOVIES_CYCLES := $(if $(wildcard $(MOVIES_BIN_DIR)/musashi_cycles.bin),$(MOVIES_BIN_DIR)/musashi_cycles.bin,$(BUILD)/oracle/musashi_cycles.bin)

.PHONY: movies-generate movies-measure movies-report check-movies

movies-generate:
	@python3 tools/make_movie.py $(wildcard movies/*.script.txt)

movies-measure:
	@python3 tools/movie_coverage.py measure

movies-report:
	@python3 tools/movie_coverage.py report --top 50

check-movies:
	@if [ ! -x "$(MOVIES_GAME)" ]; then \
	  echo "FAIL: check-movies missing $(MOVIES_GAME) - run ./dev build"; exit 1; \
	fi
	@if [ ! -x "$(MOVIES_RIG)" ]; then \
	  echo "FAIL: check-movies missing $(MOVIES_RIG) - run ./dev oracle"; exit 1; \
	fi
	@set -e; n=0; \
	for movie in $(MOVIES_ALL); do \
	  frames=$$(awk '/^# frames:/ { print $$3; exit }' movies/$$movie.txt); \
	  if [ -z "$$frames" ]; then frames=3000; fi; \
	  if [ "$$frames" -gt $(MOVIES_CHECK_FRAMES) ]; then frames=$(MOVIES_CHECK_FRAMES); fi; \
	  dir=$(MOVIES_RUN)/$$movie/check; \
	  mkdir -p "$$dir/game" "$$dir/rig"; \
	  if ! "$(MOVIES_GAME)" --rom $(ROM) --movie movies/$$movie.txt --frames $$frames \
	      --out "$$dir/game" > "$$dir/game.log" 2>&1; then \
	    echo "FAIL: check-movies $$movie game stopped early:"; \
	    tail -5 "$$dir/game.log"; exit 1; \
	  fi; \
	  if ! "$(MOVIES_RIG)" --cycles "$(MOVIES_CYCLES)" --rom $(ROM) \
	      --movie movies/$$movie.txt --frames $$frames \
	      --out "$$dir/rig" > "$$dir/rig.log" 2>&1; then \
	    echo "FAIL: check-movies $$movie rig stopped early:"; \
	    tail -5 "$$dir/rig.log"; exit 1; \
	  fi; \
	  if ! python3 tools/compare_runs.py "$$dir/game" "$$dir/rig" \
	      --require fb,ram,vram,cram,vsram,regs --name "game-rig-$$movie" \
	      > "$$dir/compare.txt" 2>&1; then \
	    cat "$$dir/compare.txt"; \
	    echo "FAIL: check-movies $$movie game differs from rig"; exit 1; \
	  fi; \
	  if ! awk -v want=$$frames '/^fb:/ { if ($$2 != "compared=" want) exit 1 }' \
	      "$$dir/compare.txt"; then \
	    echo "FAIL: check-movies $$movie compared fewer than $$frames frames"; \
	    cat "$$dir/compare.txt"; exit 1; \
	  fi; \
	  echo "check-movies $$movie frames=$$frames equal"; \
	  n=$$((n + 1)); \
	done; \
	if [ -f "$(MOVIES_COVERAGE)/report.json" ]; then \
	  python3 tools/movie_coverage.py summary; \
	else \
	  echo "coverage: not measured (run ./dev movies-measure)"; \
	fi; \
	echo "PASS: check-movies movies=$$n"
