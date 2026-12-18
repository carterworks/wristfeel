#include "m68k.h"
#include "m68k_hand.h"

void hand_05C3F6(struct cpu *c)
{
  SYNC(0x05C3F6);
  CHARGE(112);
  m68k_rts(c);
}
