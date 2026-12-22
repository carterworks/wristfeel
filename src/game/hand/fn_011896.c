#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_011896(struct cpu *c)
{
  SYNC(0x011896);
  CHARGE(112);
  m68k_rts(c);
}
