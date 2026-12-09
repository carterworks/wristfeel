#include "m68k.h"
#include "m68k_hand.h"

void hand_0131BA(struct cpu *c)
{
  SYNC(0x0131BA);
  CHARGE(112);
  m68k_rts(c);
}
