# Input movies and their light check.  The Makefile includes mk/*.mk by wildcard,
# so this file is picked up without an include line.  MOVIE is deliberately not
# set here: oracle/trace.mk and mk/pictures.mk own that variable.
MOVIES_ALL := $(patsubst movies/%.txt,%,$(filter-out %.script.txt,$(wildcard movies/*.txt)))
MOVIES_DIR := $(BUILD)/movies
MOVIES_BIN_DIR := $(MOVIES_DIR)/bin
MOVIES_RUN := $(MOVIES_DIR)/runs
MOVIES_COVERAGE := $(MOVIES_DIR)/coverage
MOVIES_CHECK_FRAMES := 600

# The game under test, never the frozen copies in $(MOVIES_BIN_DIR): those predate
# the hand-written functions and the rig's --defer option.  The rig must apply the
# game's deferral set (the addresses inside hand-written functions, where the game
# has no instruction boundary); without it the two part at the first interrupt that
# lands on one of them (work RAM, frame 236 on every movie).
MOVIES_GAME := $(BUILD)/ristar-headless
MOVIES_RIG := $(BUILD)/oracle/rig
MOVIES_CYCLES := $(BUILD)/oracle/musashi_cycles.bin
MOVIES_DEFER := $(BUILD)/gen/deferred.txt
# Both configurations of docs/notes/sound_wiring.md ("Two configurations"); the
# game and the rig always run the same one.
MOVIES_CONFIGS := sound held

.PHONY: movies-generate movies-measure movies-report check-movies

movies-generate:
	@python3 tools/make_movie.py $(wildcard movies/*.script.txt)

movies-measure:
	@python3 tools/movie_coverage.py measure

movies-report:
	@python3 tools/movie_coverage.py report --top 50

check-movies: $(MOVIES_GAME) $(MOVIES_RIG) $(MOVIES_CYCLES)
	@for f in "$(MOVIES_GAME)" "$(MOVIES_RIG)"; do \
	  if [ ! -x "$$f" ]; then echo "FAIL: check-movies missing $$f - run ./dev build and ./dev oracle"; exit 1; fi; \
	done
	@if [ ! -f "$(MOVIES_DEFER)" ]; then \
	  echo "FAIL: check-movies missing $(MOVIES_DEFER) - run ./dev build"; exit 1; \
	fi
	@set -e; n=0; \
	for movie in $(MOVIES_ALL); do \
	  frames=$$(awk '/^# frames:/ { print $$3; exit }' movies/$$movie.txt); \
	  if [ -z "$$frames" ]; then frames=3000; fi; \
	  if [ "$$frames" -gt $(MOVIES_CHECK_FRAMES) ]; then frames=$(MOVIES_CHECK_FRAMES); fi; \
	  for config in $(MOVIES_CONFIGS); do \
	    case $$config in held) flag=--z80-held ;; *) flag= ;; esac; \
	    dir=$(MOVIES_RUN)/$$movie/check-$$config; \
	    mkdir -p "$$dir/game" "$$dir/rig"; \
	    if ! "$(MOVIES_GAME)" --rom $(ROM) --movie movies/$$movie.txt --frames $$frames $$flag \
	        --out "$$dir/game" > "$$dir/game.log" 2>&1; then \
	      echo "FAIL: check-movies $$movie $$config game stopped early:"; \
	      tail -5 "$$dir/game.log"; exit 1; \
	    fi; \
	    if ! "$(MOVIES_RIG)" --cycles "$(MOVIES_CYCLES)" --defer "$(MOVIES_DEFER)" --rom $(ROM) \
	        --movie movies/$$movie.txt --frames $$frames $$flag \
	        --out "$$dir/rig" > "$$dir/rig.log" 2>&1; then \
	      echo "FAIL: check-movies $$movie $$config rig stopped early:"; \
	      tail -5 "$$dir/rig.log"; exit 1; \
	    fi; \
	    if ! python3 tools/compare_runs.py "$$dir/game" "$$dir/rig" \
	        --require fb,ram,vram,cram,vsram,regs --name "game-rig-$$movie-$$config" \
	        > "$$dir/compare.txt" 2>&1; then \
	      cat "$$dir/compare.txt"; \
	      echo "FAIL: check-movies $$movie $$config game differs from rig"; exit 1; \
	    fi; \
	    if ! awk -v want=$$frames '/^fb:/ { if ($$2 != "compared=" want) exit 1 }' \
	        "$$dir/compare.txt"; then \
	      echo "FAIL: check-movies $$movie $$config compared fewer than $$frames frames"; \
	      cat "$$dir/compare.txt"; exit 1; \
	    fi; \
	    echo "check-movies $$movie $$config frames=$$frames equal"; \
	  done; \
	  n=$$((n + 1)); \
	done; \
	if [ -f "$(MOVIES_COVERAGE)/report.json" ]; then \
	  python3 tools/movie_coverage.py summary; \
	else \
	  echo "coverage: not measured (run ./dev movies-measure)"; \
	fi; \
	echo "PASS: check-movies movies=$$n configs=$(words $(MOVIES_CONFIGS))"
