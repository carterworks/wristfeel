VDP_RENDER_TEST := $(BUILD)/tests/vdp_render_test

$(VDP_RENDER_TEST): tests/platform/vdp_render_test.c src/platform/vdp_render.c src/platform/vdp.h
	@mkdir -p $(BUILD)/tests
	$(CC) -O2 -g -Wall -Wextra -Isrc/platform -o $@ tests/platform/vdp_render_test.c src/platform/vdp_render.c

$(BUILD)/ref/render/hashes.txt: movies/level1.txt $(ORACLE)/refemu
	@mkdir -p $(BUILD)/ref
	$(ORACLE)/refemu --rom $(ROM) --out $(BUILD)/ref/render --movie movies/level1.txt --frames 3600 --frame-every 1 --state-every 20

VDP_RENDER_FLOOR := tests/platform/vdp_render_floor.txt

.PHONY: check-vdp-render
check-vdp-render: $(VDP_RENDER_TEST) $(BUILD)/ref/render/hashes.txt
	@$(VDP_RENDER_TEST) $(BUILD)/ref/render --floor $(VDP_RENDER_FLOOR)

.PHONY: check-vdp-render-control
check-vdp-render-control: $(VDP_RENDER_TEST) $(BUILD)/ref/render/hashes.txt
	@tests/platform/vdp_render_floor_control.sh
