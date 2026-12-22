#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0417AC(struct cpu *c)
{
  SYNC(0x0417AC);

  /* Each load overwrites the last, so only the high byte of the +0x48 word and the state byte survive in d1. */
  uint16_t previous = (uint16_t)object_slot_previous_read(c->a[1]);
  uint8_t state = level_object_state_read(c->a[1]);

  c->d[1] = (uint32_t)((previous & 0xFF00u) | state);
  m68k_flags_move8(c, state);
  CHARGE(70 + 4 * 28 + 6 * 84 + 112);
  m68k_rts(c);
}
