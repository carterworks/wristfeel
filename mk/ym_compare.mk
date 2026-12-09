YM_COMPARE_WORK := $(BUILD)/work/ym_compare
YM_COMPARE_DEFAULT := $(YM_COMPARE_WORK)/ymrender_default
YM_COMPARE_LADDER := $(YM_COMPARE_WORK)/ymrender_ladder
YM_COMPARE_PSG := $(YM_COMPARE_WORK)/psgrender
YM_COMPARE_SRCS := src/platform/ym2612.c src/platform/ym2612.h

$(YM_COMPARE_DEFAULT): tests/ym/ymrender.c $(YM_COMPARE_SRCS)
	@mkdir -p $(YM_COMPARE_WORK)
	$(CC) -O2 -std=c11 -Wall -Wextra -Werror -DYM2612_BUSY_VECTORS=1 \
	  -Isrc/platform -o $@ tests/ym/ymrender.c src/platform/ym2612.c -lm

$(YM_COMPARE_LADDER): tests/ym/ymrender.c $(YM_COMPARE_SRCS)
	@mkdir -p $(YM_COMPARE_WORK)
	$(CC) -O2 -std=c11 -Wall -Wextra -Werror -DYM2612_BUSY_VECTORS=1 \
	  -DYM2612_LADDER=1 -Isrc/platform -o $@ tests/ym/ymrender.c \
	  src/platform/ym2612.c -lm

$(YM_COMPARE_PSG): tests/ym_compare/psgrender.c src/platform/psg.c src/platform/psg.h
	@mkdir -p $(YM_COMPARE_WORK)
	$(CC) -O2 -std=c11 -Wall -Wextra -Werror -Isrc/platform -o $@ \
	  tests/ym_compare/psgrender.c src/platform/psg.c -lm

.PHONY: ym-compare
ym-compare: $(YM_COMPARE_DEFAULT) $(YM_COMPARE_LADDER) $(YM_COMPARE_PSG)
	@python3 tools/ym_compare.py \
	  --ymref $(BUILD)/oracle/ym/ymref \
	  --ymrender-default $(YM_COMPARE_DEFAULT) \
	  --ymrender-ladder $(YM_COMPARE_LADDER) \
	  --psgrender $(YM_COMPARE_PSG)
