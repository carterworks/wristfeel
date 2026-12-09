#include "m68k.h"
#include "m68k_hand.h"

void hand_015F22(struct cpu *c)
{
  SYNC(0x015F22);
  CHARGE(112);
  m68k_rts(c);
}
