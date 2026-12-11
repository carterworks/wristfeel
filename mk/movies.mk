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
	@mkdir -p $(MOVIES_RUN); jobs=$(MOVIES_RUN)/check-jobs.txt; : >$$jobs; n=0; \
	for movie in $(MOVIES_ALL); do \
	  frames=$$(awk '/^# frames:/ { print $$3; exit }' movies/$$movie.txt); \
	  if [ -z "$$frames" ]; then frames=3000; fi; \
	  if [ "$$frames" -gt $(MOVIES_CHECK_FRAMES) ]; then frames=$(MOVIES_CHECK_FRAMES); fi; \
	  for config in $(MOVIES_CONFIGS); do \
	    echo "$$movie-$$config 128 $$frames -- bash tests/movies/check_movie.sh $$movie $$config $$frames" \
	      "$(MOVIES_GAME) $(MOVIES_RIG) $(MOVIES_CYCLES) $(MOVIES_DEFER) $(ROM) $(MOVIES_RUN)/$$movie/check-$$config" >>$$jobs; \
	  done; \
	  n=$$((n + 1)); \
	done; \
	if ! python3 tools/run_jobs.py --log-dir $(MOVIES_RUN)/check-logs $$jobs; then \
	  echo "FAIL: check-movies (each failed movie is named above with its log)"; exit 1; \
	fi; \
	if [ -f "$(MOVIES_COVERAGE)/report.json" ]; then \
	  python3 tools/movie_coverage.py summary; \
	else \
	  echo "coverage: not measured (run ./dev movies-measure)"; \
	fi; \
	echo "PASS: check-movies movies=$$n configs=$(words $(MOVIES_CONFIGS))"
