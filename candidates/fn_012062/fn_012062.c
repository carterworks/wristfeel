#include "m68k.h"
#include "m68k_hand.h"

void hand_012062(struct cpu *c)
{
  SYNC(0x012062);
  CHARGE(70 + 112);
  m68k_rts(c);
}
