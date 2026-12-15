LINE_REDRAW_GAME := $(BUILD)/tests/test_line_redraw
LINE_REDRAW_REF := $(BUILD)/tests/ref_line_redraw
LINE_REDRAW_CASES := tests/platform/line_redraw_cases.h

$(LINE_REDRAW_GAME): tests/platform/test_line_redraw.c $(LINE_REDRAW_CASES) \
    src/platform/vdp_io.c src/platform/vdp_render.c src/platform/bus.c src/platform/m68k_rt.c \
    $(wildcard src/platform/*.h)
	@mkdir -p $(dir $@)
	$(CC) -O1 -g -Wall -Wextra -Isrc/platform -Itests/platform -o $@ \
	  tests/platform/test_line_redraw.c src/platform/vdp_io.c src/platform/vdp_render.c \
	  src/platform/bus.c src/platform/m68k_rt.c

$(LINE_REDRAW_REF): tests/platform/ref_line_redraw.c $(LINE_REDRAW_CASES) $(BUILD)/oracle/refemu
	@mkdir -p $(dir $@)
	$(CC) $(REFEMU_CFLAGS) $(REFEMU_INC) -Itests/platform \
	  tests/platform/ref_line_redraw.c $(filter-out $(REFEMU_OBJDIR)/main.o,$(REFEMU_OBJS)) \
	  -lm -o $@

.PHONY: check-line-redraw
check-line-redraw: $(LINE_REDRAW_GAME) $(LINE_REDRAW_REF)
	@python3 tests/platform/check_line_redraw.py $(LINE_REDRAW_REF) $(LINE_REDRAW_GAME)
