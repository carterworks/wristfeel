#include "m68k.h"
#include "m68k_hand.h"

void hand_006D56(struct cpu *c)
{
  SYNC(0x006D56);
  CHARGE(112);
  m68k_rts(c);
}
