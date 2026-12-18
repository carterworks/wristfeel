#include "m68k.h"
#include "m68k_hand.h"

void hand_006418(struct cpu *c)
{
  SYNC(0x006418);
  CHARGE(112);
  m68k_rts(c);
}
