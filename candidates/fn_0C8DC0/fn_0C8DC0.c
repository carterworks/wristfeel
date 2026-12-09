#include "m68k.h"
#include "m68k_hand.h"

void hand_0C8DC0(struct cpu *c)
{
  SYNC(0x0C8DC0);
  CHARGE(112);
  m68k_rts(c);
}
