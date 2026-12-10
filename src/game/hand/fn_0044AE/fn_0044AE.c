#include "m68k.h"
#include "m68k_hand.h"

void hand_0044AE(struct cpu *c)
{
  SYNC(0x0044AE);
  CHARGE(112);
  m68k_rts(c);
}
