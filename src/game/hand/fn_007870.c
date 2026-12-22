#include "m68k.h"
#include "m68k_hand.h"

void hand_007870(struct cpu *c)
{
  SYNC(0x007870);
  CHARGE(112);
  m68k_rts(c);
}
