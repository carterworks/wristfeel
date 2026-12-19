#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define X_PARALLAX_MASK 0x07FF
#define X_PARALLAX_SHIFT 2
#define NTSC_Y_PARALLAX_SHIFT 5
#define PAL_Y_PARALLAX_SHIFT 6
#define WRAPPING_SUBSTATE 4
#define LEFT_MARGIN 0x40
#define WRAP_DISTANCE 0x400
#define HALF_WIDTH 0x10
#define OFFSCREEN_LEFT_BIT 0x02

static uint32_t with_low_word(uint32_t reg, uint32_t value)
{
  return (reg & 0xFFFF0000u) | (value & 0xFFFFu);
}

void hand_045350(struct cpu *c)
{
  SYNC(0x045350);

  uint32_t object = c->a[0];
  uint16_t camera_left = (uint16_t)rd16(camera_x);
  uint16_t x_share = (uint16_t)((camera_left & X_PARALLAX_MASK) >> X_PARALLAX_SHIFT);
  uint16_t x_delta = (uint16_t)(camera_left - x_share);
  c->d[1] = with_low_word(c->d[1], x_delta);
  uint16_t camera_top = (uint16_t)rd16(camera_y);
  c->d[2] = with_low_word(c->d[2], camera_top);
  unsigned shift = is_pal_read() != 0 ? PAL_Y_PARALLAX_SHIFT : NTSC_Y_PARALLAX_SHIFT;
  uint16_t y_share = (uint16_t)(camera_top >> shift);
  c->d[0] = with_low_word(c->d[0], y_share);
  m68k_flags_logic16(c, y_share);
  c->x = c->c = (uint8_t)((camera_top >> (shift - 1)) & 1u);
  if (shift == PAL_Y_PARALLAX_SHIFT)
    CHARGE(84 + 28 + 56 + 70 + 28 + 84 + 28 + 84 + 56 + 126 + 70);
  else
    CHARGE(84 + 28 + 56 + 70 + 28 + 84 + 28 + 84 + 70 + 112);

  SYNC(0x045372);
  uint16_t y_delta = (uint16_t)(camera_top - y_share);
  c->d[2] = with_low_word(c->d[2], y_delta);
  c->x = (uint8_t)(y_share > camera_top);
  uint8_t substate = level_object_substate_read(object);
  m68k_flags_cmp8(c, WRAPPING_SUBSTATE, substate, (uint8_t)(substate - WRAPPING_SUBSTATE));
  uint16_t x = level_object_x_read(object);
  int clocks = 0;
  clocks += 28 + 112;
  if ((int8_t)substate < WRAPPING_SUBSTATE) {
    uint16_t moved = (uint16_t)(x + x_delta);
    level_object_x_write(object, moved);
    m68k_flags_add16(c, x_delta, x, moved);
    clocks += 56 + 112 + 70;
  } else {
    uint16_t placed = (uint16_t)(x_delta + x);
    m68k_flags_add16(c, x, x_delta, placed);
    uint16_t camera_left_now = (uint16_t)rd16(camera_x);
    uint16_t left_limit = (uint16_t)(camera_left_now - LEFT_MARGIN);
    m68k_flags_sub16(c, LEFT_MARGIN, camera_left_now, left_limit);
    m68k_flags_cmp16(c, placed, left_limit, (uint16_t)(left_limit - placed));
    c->d[0] = with_low_word(c->d[0], left_limit);
    clocks += 70 + 84 + 84 + 56 + 28;
    if ((int16_t)left_limit < (int16_t)placed) {
      clocks += 70;
    } else {
      uint16_t wrapped = (uint16_t)(placed + WRAP_DISTANCE);
      m68k_flags_add16(c, WRAP_DISTANCE, placed, wrapped);
      placed = wrapped;
      clocks += 56 + 56;
    }
    c->d[1] = with_low_word(c->d[1], placed);
    level_object_x_write(object, placed);
    m68k_flags_move16(c, placed);
    clocks += 84;
  }
  CHARGE(clocks);

  SYNC(0x04539C);
  uint16_t y = level_object_y_read(object);
  level_object_y_write(object, (uint16_t)(y + y_delta));
  uint8_t flags = object_slot_flags_read(object);
  object_slot_flags_write(object, (uint8_t)(flags & ~OFFSCREEN_LEFT_BIT));
  uint16_t right_edge = (uint16_t)(level_object_x_read(object) + HALF_WIDTH);
  uint16_t camera_left_now = (uint16_t)rd16(camera_x);
  uint16_t past = (uint16_t)(right_edge - camera_left_now);
  c->d[1] = with_low_word(c->d[1], past);
  m68k_flags_sub16(c, camera_left_now, right_edge, past);
  clocks = 112 + 140 + 84 + 56 + 84;
  if ((int16_t)past >= 0) {
    clocks += 70 + 112;
    CHARGE(clocks);
    m68k_rts(c);
    return;
  }
  object_slot_flags_write(object, (uint8_t)(object_slot_flags_read(object) | OFFSCREEN_LEFT_BIT));
  c->z = 1;
  clocks += 56 + 140 + 112;
  CHARGE(clocks);
  m68k_rts(c);
}
