#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define MIRRORED_BIT 0x80

void hand_03BA28(struct cpu *c)
{
  SYNC(0x03BA28);

  uint32_t object = c->a[0];
  uint16_t offset_x = linked_part_offset_x_read();
  CHARGE(84 + 112);
  if ((rd8(object + object_slot_flags) & MIRRORED_BIT) != 0) {
    offset_x = (uint16_t)-offset_x;
    CHARGE(56 + 28);
  } else {
    CHARGE(70);
  }
  uint16_t x = rd16(object + object_slot_position_x);
  wr16(object + object_slot_position_x, (uint16_t)(x + offset_x));

  /* Read only now: the x store above may land on this word. */
  uint16_t offset_y = linked_part_offset_y_read();
  uint16_t y = rd16(object + object_slot_position_y);
  uint16_t moved_y = (uint16_t)(y + offset_y);
  wr16(object + object_slot_position_y, moved_y);

  c->d[0] = (c->d[0] & 0xFFFF0000u) | offset_y;
  m68k_flags_add16(c, offset_y, y, moved_y);
  CHARGE(112 + 84 + 112 + 112);
  m68k_rts(c);
}
