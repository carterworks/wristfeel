# Test oracles. Nothing built here may be linked into the game executable;
# tools/check_game_objects.sh enforces that.

ORACLE := $(BUILD)/oracle
GPGX := $(GPGX_SRC)/core
REFEMU_OBJDIR := $(ORACLE)/refemu-obj

REFEMU_CORE := \
  z80/z80 m68k/m68kcpu m68k/s68kcpu genesis vdp_ctrl vdp_render system io_ctrl mem68k memz80 \
  membnk state loadrom debug/cpuhook \
  input_hw/input input_hw/gamepad input_hw/lightgun input_hw/mouse input_hw/activator \
  input_hw/xe_1ap input_hw/teamplayer input_hw/paddle input_hw/sportspad input_hw/smash \
  input_hw/terebi_oekaki input_hw/graphic_board \
  sound/sound sound/psg sound/ym2413 sound/opll sound/ym3438 sound/ym2612 sound/blip_buf sound/eq \
  cart_hw/sram cart_hw/svp/svp cart_hw/svp/ssp16 cart_hw/ggenie cart_hw/areplay \
  cart_hw/eeprom_93c cart_hw/eeprom_i2c cart_hw/eeprom_spi cart_hw/flash_cfi cart_hw/yx5200 \
  cart_hw/md_cart cart_hw/sms_cart cart_hw/megasd \
  cd_hw/scd cd_hw/cdd cd_hw/cdc cd_hw/gfx cd_hw/pcm cd_hw/cd_cart \
  ntsc/sms_ntsc ntsc/md_ntsc

REFEMU_OBJS := $(addprefix $(REFEMU_OBJDIR)/,$(addsuffix .o,$(REFEMU_CORE))) $(REFEMU_OBJDIR)/main.o
REFEMU_INC := -Ioracle/refemu -I$(GPGX) -I$(GPGX)/z80 -I$(GPGX)/m68k -I$(GPGX)/sound \
  -I$(GPGX)/input_hw -I$(GPGX)/cart_hw -I$(GPGX)/cart_hw/svp -I$(GPGX)/cd_hw -I$(GPGX)/ntsc \
  -I$(GPGX)/debug -I$(GPGX_SRC)/sdl -I$(GPGX)/sound/minimp3
REFEMU_CFLAGS := -O2 -std=gnu99 -fcommon -w -DLSB_FIRST -DUSE_32BPP_RENDERING -DHOOK_CPU \
  -DMAXROMSIZE=33554432 -DHAVE_YM3438_CORE -DHAVE_OPLL_CORE -DHAVE_ALLOCA_H

$(REFEMU_OBJDIR)/main.o: oracle/refemu/main.c oracle/refemu/osd.h src/platform/movie.h src/platform/snapshot.h
	@mkdir -p $(dir $@)
	$(CC) -c $(REFEMU_CFLAGS) $(REFEMU_INC) $< -o $@

$(REFEMU_OBJDIR)/%.o: $(GPGX)/%.c
	@mkdir -p $(dir $@)
	$(CC) -c $(REFEMU_CFLAGS) $(REFEMU_INC) $< -o $@

$(ORACLE)/refemu: $(REFEMU_OBJS)
	$(CC) $^ -lm -o $@

.PHONY: oracle
oracle: $(ORACLE)/refemu
