#include "m68k.h"
#include "m68k_hand.h"

void hand_000528(struct cpu *c)
{
  SYNC(0x000528);
  CHARGE(112);
  m68k_rts(c);
}
