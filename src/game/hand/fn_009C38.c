#include "m68k.h"
#include "m68k_hand.h"

void hand_009C38(struct cpu *c)
{
  SYNC(0x009C38);
  CHARGE(112);
  m68k_rts(c);
}
