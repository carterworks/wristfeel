#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ANIMATE_PALETTE 0x01
#define EVERY_8_FRAMES 0x07
#define EVERY_4_FRAMES 0x03
#define EVERY_2_FRAMES 0x01
#define LINE1_COLOUR13_LAST_STEP 14
#define TWO_STEP_LAST_STEP 1
#define CORNER_FLAG 0x10
#define CORNER_LEFT_X 0x110
#define CORNER_BOTTOM_Y 0xE0

static uint32_t with_low_word(uint32_t reg, uint16_t value) { return (reg & 0xFFFF0000u) | value; }

static uint32_t short_address(uint32_t address) { return (uint32_t)(int32_t)(int16_t)address; }

static uint32_t word_entry(uint32_t table, uint16_t step)
{
  return table + (uint32_t)(int32_t)(int16_t)(uint16_t)(step * 2);
}

static int step_wraps(uint16_t step, uint16_t last_step)
{
  return (int16_t)step > (int16_t)last_step;
}

void hand_013D80(struct cpu *c)
{
  SYNC(0x013D80);
  uint8_t flags = scene_flags_read();
  c->z = (uint8_t)((flags & ANIMATE_PALETTE) == 0);
  scene_flags_write((uint8_t)(flags & ~ANIMATE_PALETTE));
  int clocks = 0;
  clocks += 140;
  if (flags & ANIMATE_PALETTE) {
    clocks += 56;
    CHARGE(clocks);
    SYNC(0x013D88);
    uint16_t phase = (uint16_t)(frame_counter_read() & EVERY_8_FRAMES);
    c->d[1] = with_low_word(c->d[1], phase);
    m68k_flags_logic16(c, phase);
    clocks = 84 + 56;
    if (phase == 0) {
      c->a[0] = short_address(palette_buffer + palette_line_layout_size);
      uint16_t step = scene_18_line1_colour13_step_read();
      uint16_t next = (uint16_t)(step + 1);
      m68k_flags_add16(c, 1, step, next);
      m68k_flags_cmp16(c, LINE1_COLOUR13_LAST_STEP, next,
                       (uint16_t)(next - LINE1_COLOUR13_LAST_STEP));
      clocks += 56 + 56 + 84 + 28 + 56;
      if ((int16_t)next <= LINE1_COLOUR13_LAST_STEP) {
        clocks += 70;
      } else {
        next = 0;
        c->d[0] = 0;
        m68k_flags_move32(c, 0);
        clocks += 56 + 28;
      }
      c->d[0] = with_low_word(c->d[0], next);
      CHARGE(clocks);
      SYNC(0x013DA4);
      next = (uint16_t)c->d[0];
      scene_18_line1_colour13_step_write(next);
      c->d[0] = with_low_word(c->d[0], (uint16_t)(next * 2));
      c->x = (uint8_t)(next >> 15);
      uint16_t colour = rd16(word_entry(scene_18_line1_colour13_table, next));
      palette_line_layout_colour13_write(c->a[0], colour);
      m68k_flags_move16(c, colour);
      phase = (uint16_t)c->d[1];
      clocks = 84 + 28 + 154;
    } else {
      clocks += 70;
    }
    phase &= EVERY_4_FRAMES;
    c->d[1] = with_low_word(c->d[1], phase);
    m68k_flags_logic16(c, phase);
    clocks += 56;
    if (phase == 0) {
      c->a[0] = short_address(palette_buffer + palette_line_layout_size);
      uint16_t next = (uint16_t)(scene_18_line1_colour15_step_read() + 1);
      int wraps = step_wraps(next, TWO_STEP_LAST_STEP);
      if (wraps) {
        next = 0;
        c->d[0] = 0;
      }
      scene_18_line1_colour15_step_write(next);
      c->d[0] = with_low_word(c->d[0], (uint16_t)(next * 2));
      c->x = (uint8_t)(next >> 15);
      uint16_t colour = rd16(word_entry(scene_18_line1_colour15_table, next));
      palette_line_layout_colour15_write(c->a[0], colour);
      m68k_flags_move16(c, colour);
      clocks += 56 + 56 + 84 + 28 + 56 + 84 + 28 + 154;
      clocks += wraps ? 56 + 28 : 70;
    } else {
      clocks += 70;
    }
    CHARGE(clocks);
    SYNC(0x013DD4);
    phase = (uint16_t)((uint16_t)c->d[1] & EVERY_2_FRAMES);
    c->d[1] = with_low_word(c->d[1], phase);
    m68k_flags_logic16(c, phase);
    clocks = 56;
    if (phase == 0) {
      c->a[0] = short_address(palette_buffer);
      uint16_t next = (uint16_t)(scene_18_line0_colour13_step_read() + 1);
      int wraps = step_wraps(next, TWO_STEP_LAST_STEP);
      if (wraps) {
        next = 0;
        c->d[0] = 0;
      }
      scene_18_line0_colour13_step_write(next);
      c->d[0] = with_low_word(c->d[0], (uint16_t)(next * 2));
      c->x = (uint8_t)(next >> 15);
      uint16_t colour = rd16(word_entry(scene_18_line0_colour13_table, next));
      palette_line_layout_colour13_write(c->a[0], colour);
      m68k_flags_move16(c, colour);
      clocks += 56 + 56 + 84 + 28 + 56 + 84 + 28 + 154;
      clocks += wraps ? 56 + 28 : 70;
    } else {
      clocks += 70;
    }
  } else {
    clocks += 70;
  }
  CHARGE(clocks);
  SYNC(0x013DF8);
  c->a[1] = short_address(player_object);
  uint16_t x = player_object_layout_x_read(player_object);
  uint16_t y = player_object_layout_y_read(player_object);
  c->d[1] = with_low_word(c->d[1], x);
  c->d[2] = with_low_word(c->d[2], y);
  uint8_t player_flags = object_slot_flags_read(player_object);
  c->z = (uint8_t)((player_flags & CORNER_FLAG) == 0);
  object_slot_flags_write(player_object, (uint8_t)(player_flags & ~CORNER_FLAG));
  m68k_flags_cmp16(c, CORNER_LEFT_X, x, (uint16_t)(x - CORNER_LEFT_X));
  clocks = 56 + 84 + 84 + 140 + 56;
  if ((int16_t)x < CORNER_LEFT_X) {
    clocks += 70 + 112;
    CHARGE(clocks);
    m68k_rts(c);
    return;
  }
  m68k_flags_cmp16(c, CORNER_BOTTOM_Y, y, (uint16_t)(y - CORNER_BOTTOM_Y));
  clocks += 56 + 56;
  if ((int16_t)y > CORNER_BOTTOM_Y) {
    clocks += 70 + 112;
    CHARGE(clocks);
    m68k_rts(c);
    return;
  }
  uint8_t cleared = object_slot_flags_read(player_object);
  c->z = (uint8_t)((cleared & CORNER_FLAG) == 0);
  object_slot_flags_write(player_object, (uint8_t)(cleared | CORNER_FLAG));
  clocks += 56 + 140 + 112;
  CHARGE(clocks);
  m68k_rts(c);
}
