YM := $(BUILD)/oracle/ym
YM_OBJ := $(YM)/obj
YM_GPGX := $(GPGX_SRC)/core
YM_CFLAGS := -O2 -std=gnu99 -fcommon -w -Ioracle/ym -I$(YM_GPGX) -I$(YM_GPGX)/z80 -I$(YM_GPGX)/m68k \
  -I$(YM_GPGX)/sound -I$(YM_GPGX)/input_hw -I$(YM_GPGX)/cart_hw -I$(YM_GPGX)/cart_hw/svp \
  -I$(YM_GPGX)/cd_hw -I$(YM_GPGX)/ntsc -I$(YM_GPGX)/debug -I$(GPGX_SRC)/sdl -I$(YM_GPGX)/sound/minimp3
YM_CORE_SRCS := $(YM_GPGX)/sound/ym2612.c $(YM_GPGX)/sound/psg.c $(YM_GPGX)/sound/blip_buf.c
YM_CORE_OBJS := $(patsubst $(YM_GPGX)/sound/%.c,$(YM_OBJ)/%.o,$(YM_CORE_SRCS))

$(YM_OBJ)/%.o: $(YM_GPGX)/sound/%.c oracle/ym/osd.h
	@mkdir -p $(dir $@)
	$(CC) -c $(YM_CFLAGS) $< -o $@

$(YM_OBJ)/ymref.o: oracle/ym/ymref.c oracle/ym/osd.h
	@mkdir -p $(dir $@)
	$(CC) -c $(YM_CFLAGS) $< -o $@

$(YM)/ymref: $(YM_OBJ)/ymref.o $(YM_CORE_OBJS)
	$(CC) $^ -lm -o $@

oracle: $(YM)/ymref

.PHONY: ym-vectors check-ym-oracle

ym-vectors: $(YM)/ymref
	@mkdir -p $(BUILD)/ym_vectors
	@for f in $(sort $(wildcard tests/ym_vectors/*.log)); do \
	  n=$$(basename $$f .log); \
	  if [ -f tests/ym_vectors/$$n.expect ]; then \
	    $(YM)/ymref --log $$f --out $(BUILD)/ym_vectors/$$n.raw --status-log $(BUILD)/ym_vectors/$$n.status || exit 1; \
	    diff -u tests/ym_vectors/$$n.expect $(BUILD)/ym_vectors/$$n.status || exit 1; \
	  else \
	    $(YM)/ymref --log $$f --out $(BUILD)/ym_vectors/$$n.raw || exit 1; \
	  fi; \
	done

check-ym-oracle: $(YM)/ymref
	@$(YM)/ymref --selftest
	@test -s docs/hw/ym2612_spec.md && test -s docs/hw/psg_spec.md || \
	  (echo "FAIL: check-ym-oracle spec missing"; exit 1)
