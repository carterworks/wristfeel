#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0272A4(struct cpu *c)
{
  SYNC(0x0272A4);

  uint32_t object = c->a[0];
  uint16_t line_y = scene_3_moving_y_read();
  wr16(object + object_slot_position_y, line_y);
  uint8_t bottom_offset = rd8(object + surface_object_bottom_offset);
  uint16_t negated_offset = (uint16_t)-bottom_offset;
  uint16_t standing_y = (uint16_t)(line_y + negated_offset);
  wr16(object + object_slot_position_y, standing_y);

  c->d[1] = negated_offset;
  m68k_flags_add16(c, negated_offset, line_y, standing_y);
  CHARGE(140 + 28 + 84 + 28 + 112 + 112);
  m68k_rts(c);
}
