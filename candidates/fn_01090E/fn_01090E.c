#include "m68k.h"
#include "m68k_hand.h"

void hand_01090E(struct cpu *c)
{
  SYNC(0x01090E);
  CHARGE(112);
  m68k_rts(c);
}
