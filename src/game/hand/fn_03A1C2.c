#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define OFFSET_ROW_SHIFT 2
#define QUARTER_PERIOD_BYTES 0x80
#define SWING_SCALE_SHIFT 6

static uint32_t with_low_word(uint32_t reg, uint16_t low_word)
{
  return (reg & 0xFFFF0000u) | low_word;
}

void hand_03A1C2(struct cpu *c)
{
  SYNC(0x03A1C2);

  uint32_t part = c->a[0];
  uint32_t owner = c->a[1];
  uint16_t row_offset = (uint16_t)(level_object_substate_read(part) << OFFSET_ROW_SHIFT);
  uint32_t offset_row = routine_4c8_part_offset_table + row_offset;
  uint16_t x = (uint16_t)(level_object_x_read(owner) + rd16(offset_row));
  offset_row += 2;
  uint16_t y = (uint16_t)(level_object_y_read(owner) + rd16(offset_row));
  c->d[1] = with_low_word(c->d[1], x);
  c->d[2] = with_low_word(c->d[2], y);
  uint8_t angle = rd8(part + routine_4c8_object_angle);
  uint16_t cosine_offset = (uint16_t)(angle + angle);
  c->d[0] = cosine_offset;
  m68k_flags_add16(c, angle, angle, cosine_offset);
  c->a[2] = sine_table + QUARTER_PERIOD_BYTES;
  CHARGE(28 + 84 + 70 + 84 + 84 + 98 + 98 + 28 + 84 + 28 + 84);

  SYNC(0x03A1E8);

  uint16_t cosine = rd16(c->a[2] + cosine_offset);
  uint16_t swing = (uint16_t)((int16_t)(uint16_t)-cosine >> SWING_SCALE_SHIFT);
  c->d[3] = with_low_word(c->d[3], swing);
  x = (uint16_t)(x + swing);
  c->d[1] = with_low_word(c->d[1], x);
  uint16_t owner_offset = routine_4c8_owner_part_y_offset_read(owner);
  uint16_t half_offset = (uint16_t)((int16_t)owner_offset >> 1);
  c->d[4] = with_low_word(c->d[4], half_offset);
  uint16_t placed_y = (uint16_t)(y + half_offset);
  c->d[2] = with_low_word(c->d[2], placed_y);
  level_object_x_write(part, x);
  level_object_y_write(part, placed_y);
  m68k_flags_add16(c, half_offset, y, placed_y);
  m68k_flags_move16(c, placed_y);
  CHARGE(98 + 28 + 126 + 28 + 84 + 56 + 28 + 84 + 84 + 112);
  m68k_rts(c);
}
