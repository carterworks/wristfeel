# The long movies of movies/long/ (docs/notes/coverage.md): too slow for ./dev test,
# so no wildcard of check-movies, check-hand or check-ref-pictures reaches them.
# check-movies-long runs each one to its last frame and fails on any early stop (a trap);
# it keeps going after a failure so one run lists every trap.
MOVIES_LONG := $(patsubst movies/long/%.txt,%,$(filter-out %.script.txt,$(wildcard movies/long/*.txt)))
MOVIES_LONG_CONFIGS ?= sound held
MOVIES_LONG_RUN := $(BUILD)/movies/long

.PHONY: check-movies-long

check-movies-long: $(MOVIES_GAME)
	@if [ ! -x "$(MOVIES_GAME)" ]; then echo "FAIL: check-movies-long missing $(MOVIES_GAME) - run ./dev build"; exit 1; fi
	@mkdir -p $(MOVIES_LONG_RUN); n=0; frames_all=0; failed=; \
	for movie in $(MOVIES_LONG); do \
	  frames=$$(awk '/^# frames:/ { print $$3; exit }' movies/long/$$movie.txt); \
	  for config in $(MOVIES_LONG_CONFIGS); do \
	    case $$config in held) flag=--z80-held ;; *) flag= ;; esac; \
	    log=$(MOVIES_LONG_RUN)/$$movie-$$config.log; \
	    if "$(MOVIES_GAME)" --rom $(ROM) --movie movies/long/$$movie.txt --frames $$frames $$flag > $$log 2>&1; then \
	      echo "check-movies-long $$movie $$config frames=$$frames ran to the end"; \
	    else \
	      echo "check-movies-long $$movie $$config frames=$$frames STOPPED: $$(grep -m1 -e 'UNKNOWN TARGET' -e TRAP $$log || tail -1 $$log)"; \
	      failed="$$failed $$movie/$$config"; \
	    fi; \
	    n=$$((n + 1)); frames_all=$$((frames_all + frames)); \
	  done; \
	done; \
	if [ -n "$$failed" ]; then echo "FAIL: check-movies-long stopped:$$failed"; exit 1; fi; \
	echo "PASS: check-movies-long runs=$$n configs=$(words $(MOVIES_LONG_CONFIGS)) frames=$$frames_all"
