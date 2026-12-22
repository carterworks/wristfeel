#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define OFFSET_X -8
#define HEIGHT_ABOVE_PARENT 0x1E
#define MIRROR_BIT 0x80

void hand_025D1E(struct cpu *c)
{
  SYNC(0x025D1E);

  uint32_t object = c->a[0];
  uint32_t parent = c->a[5];
  uint16_t offset_x = (uint16_t)OFFSET_X;
  int clocks = 0;
  clocks += 56 + 112 + 84 + 84 + 84 + 56 + 84 + 112;
  if (rd8(parent + object_slot_flags) & MIRROR_BIT) {
    offset_x = (uint16_t)-offset_x;
    clocks += 56 + 28;
  } else {
    clocks += 70;
  }

  wr16(object + object_slot_position_x,
       (uint16_t)(rd16(parent + object_slot_position_x) + offset_x));
  uint16_t parent_y = rd16(parent + object_slot_position_y);
  uint16_t y = (uint16_t)(parent_y - HEIGHT_ABOVE_PARENT);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
  m68k_flags_sub16(c, HEIGHT_ABOVE_PARENT, parent_y, y);
  wr16(object + object_slot_position_y, y);
  m68k_flags_move16(c, y);

  CHARGE(clocks);
  m68k_rts(c);
}
