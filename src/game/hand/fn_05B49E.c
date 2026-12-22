#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_05B49E(struct cpu *c)
{
  SYNC(0x05B49E);

  uint32_t zero = 0;
  c->d[4] = zero;
  m68k_flags_move32(c, zero);

  CHARGE(70 + 28 + 112);
  m68k_rts(c);
}
