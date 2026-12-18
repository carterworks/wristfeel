#include "m68k.h"
#include "m68k_hand.h"

void hand_05666C(struct cpu *c)
{
  SYNC(0x05666C);
  CHARGE(112);
  m68k_rts(c);
}
