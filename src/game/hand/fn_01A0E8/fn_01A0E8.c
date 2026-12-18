#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_01A0E8(struct cpu *c)
{
  SYNC(0x01A0E8);

  uint16_t y = rd16(c->a[0] + object_slot_position_y);
  uint16_t shared = rd16(gameplay_shared_value);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
  m68k_flags_cmp16(c, shared, y, (uint16_t)(y - shared));

  /* The bls lands on the rts either way; only its not-taken time differs. */
  int at_or_below = y <= shared;
  CHARGE(84 + 84 + 70 + 112 + (at_or_below ? 0 : 14));
  m68k_rts(c);
}
