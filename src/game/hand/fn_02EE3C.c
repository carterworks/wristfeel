#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define MIRROR_BIT 0x80
#define UNMIRRORED_MASK 0x7F
#define MIRROR_LIMIT_X 0x120

void hand_02EE3C(struct cpu *c)
{
  SYNC(0x02EE3C);

  uint32_t object = c->a[0];
  uint8_t flags = (uint8_t)(object_slot_flags_read(object) & UNMIRRORED_MASK);
  object_slot_flags_write(object, flags);
  uint16_t screen_x = object_slot_screen_x_read(object);
  m68k_flags_cmp16(c, MIRROR_LIMIT_X, screen_x, (uint16_t)(screen_x - MIRROR_LIMIT_X));
  if ((int16_t)screen_x >= MIRROR_LIMIT_X) {
    CHARGE(140 + 112 + 70 + 112);
  } else {
    object_slot_flags_write(object, (uint8_t)(object_slot_flags_read(object) | MIRROR_BIT));
    /* The bset tests the bit the bclr above just cleared. */
    c->z = 1;
    CHARGE(140 + 112 + 56 + 140 + 112);
  }
  m68k_rts(c);
}
