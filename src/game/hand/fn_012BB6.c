#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PRIORITY_LINE 0xA8
#define LOW_PRIORITY_FLAG 0x10u

void hand_012BB6(struct cpu *c)
{
  SYNC(0x012BB6);

  uint32_t object = c->a[1];
  uint16_t y = level_object_y_read(object);
  c->d[2] = (c->d[2] & 0xFFFF0000u) | y;
  m68k_flags_cmp16(c, PRIORITY_LINE, y, (uint16_t)(y - PRIORITY_LINE));

  uint8_t flags = object_slot_flags_read(object);
  c->z = (uint8_t)((flags & LOW_PRIORITY_FLAG) == 0);
  if ((int16_t)y > PRIORITY_LINE) {
    object_slot_flags_write(object, (uint8_t)(flags | LOW_PRIORITY_FLAG));
    CHARGE(84 + 56 + 56 + 140 + 112);
  } else {
    object_slot_flags_write(object, (uint8_t)(flags & (~LOW_PRIORITY_FLAG & 0xFF)));
    CHARGE(84 + 56 + 70 + 140 + 112);
  }
  m68k_rts(c);
}
