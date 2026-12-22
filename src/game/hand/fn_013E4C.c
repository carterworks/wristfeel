#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PALETTE_STEP_REQUEST 0x01u
#define BACKDROP_FADE_FRAMES 5u
#define BACKDROP_FADE_STEP 2u
#define LINE0_CYCLE_FRAME_MASK 0x3u
#define LINE1_CYCLE_FRAME_MASK 0x7u
#define LAST_CYCLE_STEP 2
#define LINE0_ENTRY_SHIFT 3
#define LINE1_ENTRY_SHIFT 4

static uint32_t with_low_word(uint32_t reg, uint16_t value)
{
  return (reg & 0xFFFF0000u) | value;
}

void hand_013E4C(struct cpu *c)
{
  SYNC(0x013E4C);
  uint8_t flags = scene_flags_read();
  scene_flags_write((uint8_t)(flags & ~PALETTE_STEP_REQUEST));
  c->z = (uint8_t)((flags & PALETTE_STEP_REQUEST) == 0);
  if ((flags & PALETTE_STEP_REQUEST) == 0) {
    CHARGE(140 + 70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(140 + 84);
  SYNC(0x013E56);

  uint16_t timer = scene_20_backdrop_fade_timer_read();
  uint16_t counted = (uint16_t)(timer - 1);
  scene_20_backdrop_fade_timer_write(counted);
  /* subq sets X like C */
  c->x = (uint8_t)(timer == 0);
  CHARGE(140);
  if ((int16_t)counted >= 0) {
    CHARGE(70);
  } else {
    scene_20_backdrop_fade_timer_write(BACKDROP_FADE_FRAMES);
    uint16_t colour = scene_20_backdrop_colour_read();
    uint16_t faded = (uint16_t)(colour - BACKDROP_FADE_STEP);
    /* subq sets X like C */
    c->x = (uint8_t)(colour < BACKDROP_FADE_STEP);
    CHARGE(84 + 140 + 112 + 28);
    if ((int16_t)faded >= 0) {
      CHARGE(70);
    } else {
      faded = 0;
      CHARGE(56 + 56);
    }
    c->d[0] = with_low_word(c->d[0], faded);
    scene_20_backdrop_colour_write(faded);
    wr16(palette_buffer, faded);
    CHARGE(112 + 84);
  }
  uint16_t line0_phase = (uint16_t)(frame_counter_read() & LINE0_CYCLE_FRAME_MASK);
  c->d[1] = with_low_word(c->d[1], line0_phase);
  m68k_flags_logic16(c, line0_phase);
  CHARGE(84 + 56);
  if (line0_phase != 0) {
    CHARGE(70);
  } else {
    CHARGE(56);
    SYNC(0x013E8A);

    uint32_t line0 = palette_buffer;
    /* lea ($EF00).w sign-extends the short address */
    c->a[0] = (uint32_t)(int32_t)(int16_t)line0;
    uint16_t next = (uint16_t)(scene_20_line0_cycle_step_read() + 1);
    CHARGE(56 + 112 + 28 + 56);
    if ((int16_t)next <= LAST_CYCLE_STEP) {
      c->d[0] = with_low_word(c->d[0], next);
      CHARGE(70);
    } else {
      next = 0;
      c->d[0] = 0;
      CHARGE(56 + 28);
    }
    scene_20_line0_cycle_step_write(next);
    uint16_t offset = (uint16_t)(next << LINE0_ENTRY_SHIFT);
    c->d[0] = with_low_word(c->d[0], offset);
    /* asl sets X to the last bit shifted out */
    c->x = (uint8_t)((next >> (16 - LINE0_ENTRY_SHIFT)) & 1);
    uint32_t entry = scene_20_line0_cycle_table + (uint32_t)(int32_t)(int16_t)offset;
    wr32(line0 + palette_line_layout_colour13, line0_cycle_entry_colours_13_14_read(entry));
    uint16_t colour15 = line0_cycle_entry_colour15_read(entry);
    wr16(line0 + palette_line_layout_colour15, colour15);
    m68k_flags_move16(c, colour15);
    CHARGE(112 + 84 + 210 + 154);
  }
  SYNC(0x013EB2);

  uint16_t line1_phase = (uint16_t)(frame_counter_read() & LINE1_CYCLE_FRAME_MASK);
  c->d[1] = with_low_word(c->d[1], line1_phase);
  if (line1_phase != 0) {
    m68k_flags_logic16(c, line1_phase);
    CHARGE(84 + 56 + 70 + 112);
    m68k_rts(c);
    return;
  }
  uint32_t line1 = palette_buffer + palette_line_layout_size;
  /* lea ($EF20).w sign-extends the short address */
  c->a[0] = (uint32_t)(int32_t)(int16_t)line1;
  uint16_t step = scene_20_line1_cycle_step_read();
  uint16_t raised = (uint16_t)(step + 1);
  /* addq sets X like C */
  c->x = (uint8_t)(step == 0xFFFFu);
  CHARGE(84 + 56 + 56 + 56 + 112 + 28 + 56);
  if ((int16_t)raised <= LAST_CYCLE_STEP) {
    c->d[0] = with_low_word(c->d[0], raised);
    m68k_flags_cmp16(c, LAST_CYCLE_STEP, raised, (uint16_t)(raised - LAST_CYCLE_STEP));
    CHARGE(70);
  } else {
    c->d[0] = 0;
    m68k_flags_move32(c, 0);
    CHARGE(56 + 28);
  }
  SYNC(0x013ED0);

  uint16_t next = (uint16_t)c->d[0];
  line1 = palette_buffer + palette_line_layout_size;
  scene_20_line1_cycle_step_write(next);
  uint16_t offset = (uint16_t)(next << LINE1_ENTRY_SHIFT);
  c->d[0] = with_low_word(c->d[0], offset);
  /* asl sets X to the last bit shifted out */
  c->x = (uint8_t)((next >> (16 - LINE1_ENTRY_SHIFT)) & 1);
  uint32_t entry = scene_20_line1_cycle_table + (uint32_t)(int32_t)(int16_t)offset;
  wr32(line1 + palette_line_layout_colour9, line1_cycle_entry_colours_9_10_read(entry));
  wr16(line1 + palette_line_layout_colour11, line1_cycle_entry_colour11_read(entry));
  wr32(line1 + palette_line_layout_colour13, line1_cycle_entry_colours_13_14_read(entry));
  uint16_t colour15 = line1_cycle_entry_colour15_read(entry);
  wr16(line1 + palette_line_layout_colour15, colour15);
  m68k_flags_move16(c, colour15);
  CHARGE(112 + 98 + 210 + 154 + 210 + 154 + 112);
  m68k_rts(c);
}
