YM_WORK := $(BUILD)/work/ym
YM_SRCS := src/platform/ym2612.c src/platform/ym2612.h
YM_TEST := $(YM_WORK)/check_ym
YM_RENDER := $(YM_WORK)/ymrender
YM_BUSY := $(YM_WORK)/check_ym_busy
YM_VECTOR_BUSY := $(YM_WORK)/check_ym_busy_vectors
YM_LADDER := $(YM_WORK)/check_ym_ladder
YM_VECTORS := tests/ym_vectors

$(YM_TEST): tests/ym/test_ym.c $(YM_SRCS)
	@mkdir -p $(YM_WORK)
	$(CC) -O2 -std=c11 -Wall -Wextra -Werror -Isrc/platform -o $@ \
	  tests/ym/test_ym.c src/platform/ym2612.c -lm

$(YM_RENDER): tests/ym/ymrender.c $(YM_SRCS)
	@mkdir -p $(YM_WORK)
	$(CC) -O2 -std=c11 -Wall -Wextra -Werror -DYM2612_BUSY_VECTORS=1 \
	  -Isrc/platform -o $@ tests/ym/ymrender.c src/platform/ym2612.c -lm

$(YM_BUSY): tests/ym/test_busy.c $(YM_SRCS)
	@mkdir -p $(YM_WORK)
	$(CC) -O2 -std=c11 -Wall -Wextra -Werror -Isrc/platform -o $@ \
	  tests/ym/test_busy.c src/platform/ym2612.c -lm

$(YM_VECTOR_BUSY): tests/ym/test_busy.c $(YM_SRCS)
	@mkdir -p $(YM_WORK)
	$(CC) -O2 -std=c11 -Wall -Wextra -Werror -DYM2612_BUSY_VECTORS=1 \
	  -Isrc/platform -o $@ tests/ym/test_busy.c src/platform/ym2612.c -lm

$(YM_LADDER): tests/ym/test_ladder.c $(YM_SRCS)
	@mkdir -p $(YM_WORK)
	$(CC) -O2 -std=c11 -Wall -Wextra -Werror -DYM2612_LADDER=1 \
	  -Isrc/platform -o $@ tests/ym/test_ladder.c src/platform/ym2612.c -lm

.PHONY: check-ym
check-ym: $(YM_TEST) $(YM_RENDER) $(YM_BUSY) $(YM_VECTOR_BUSY) $(YM_LADDER)
	@mkdir -p $(YM_WORK)/vectors
	@set -e; logs=0; matched=0; \
	for f in $(YM_VECTORS)/*.log; do \
	  [ -e "$$f" ] || continue; \
	  b=$$(basename "$$f" .log); \
	  $(YM_RENDER) --log "$$f" --out "$(YM_WORK)/vectors/$$b.raw" \
	    --wav "$(YM_WORK)/vectors/$$b.wav" \
	    --status-log "$(YM_WORK)/vectors/$$b.status" 2>/dev/null; \
	  logs=$$((logs + 1)); \
	  if [ -f "$(YM_VECTORS)/$$b.expect" ]; then \
	    if ! diff -u "$(YM_VECTORS)/$$b.expect" "$(YM_WORK)/vectors/$$b.status"; then \
	      echo "FAIL: check-ym vector $$b status differs from reference"; exit 1; \
	    fi; \
	    matched=$$((matched + 1)); \
	  fi; \
	done; \
	echo "vectors: $$logs renders written to $(YM_WORK)/vectors, $$matched status expectations matched"; \
	$(YM_TEST) --perf; \
	$(YM_BUSY); \
	$(YM_VECTOR_BUSY); \
	$(YM_LADDER); \
	$(YM_TEST)
