#include "m68k.h"
#include "m68k_hand.h"

void hand_011612(struct cpu *c)
{
  SYNC(0x011612);
  CHARGE(70 + 112);
  m68k_rts(c);
}
