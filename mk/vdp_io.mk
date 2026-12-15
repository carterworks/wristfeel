VDP_IO_TEST := $(BUILD)/tests/test_vdp_io

$(VDP_IO_TEST): tests/platform/test_vdp_io.c src/platform/vdp_io.c src/platform/vdp_render.c src/platform/bus.c src/platform/m68k_rt.c $(wildcard src/platform/*.h)
	@mkdir -p $(BUILD)/tests
	$(CC) -O1 -g -Wall -Wextra -Isrc/platform -o $@ tests/platform/test_vdp_io.c src/platform/vdp_io.c src/platform/vdp_render.c src/platform/bus.c src/platform/m68k_rt.c

.PHONY: check-platform-vdp-io
check-platform-vdp-io: $(VDP_IO_TEST)
	@$(VDP_IO_TEST)
