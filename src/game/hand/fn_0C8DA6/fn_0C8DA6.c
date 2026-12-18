#include "m68k.h"
#include "m68k_hand.h"

void hand_0C8DA6(struct cpu *c)
{
  SYNC(0x0C8DA6);
  CHARGE(112);
  m68k_rts(c);
}
