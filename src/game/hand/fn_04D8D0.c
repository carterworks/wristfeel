#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_04D8D0(struct cpu *c)
{
  SYNC(0x04D8D0);

  uint32_t object = c->a[0];
  wr16(object + object_slot_position_x, rd16(object + routine_114_object_home_x));
  wr16(object + object_slot_position_y, rd16(object + routine_114_object_home_y));

  uint32_t entry_offset = (uint32_t)rd8(object + routine_114_object_offset_index) * 2;
  c->d[0] = entry_offset;
  uint16_t offset_x = rd16(routine_114_offset_x_table + entry_offset);
  uint16_t offset_y = rd16(routine_114_offset_y_table + entry_offset);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | offset_x;
  c->d[2] = (c->d[2] & 0xFFFF0000u) | offset_y;

  uint16_t home_x = rd16(object + object_slot_position_x);
  wr16(object + object_slot_position_x, (uint16_t)(home_x + offset_x));
  uint16_t home_y = rd16(object + object_slot_position_y);
  uint16_t y = (uint16_t)(home_y + offset_y);
  wr16(object + object_slot_position_y, y);
  m68k_flags_add16(c, offset_y, home_y, y);

  CHARGE(140 + 140 + 28 + 84 + 28 + 98 + 98 + 112 + 112 + 112);
  m68k_rts(c);
}
