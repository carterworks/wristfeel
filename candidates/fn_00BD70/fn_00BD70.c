#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_00BD70(struct cpu *c)
{
  SYNC(0x00BD70);

  CHARGE(112);
  m68k_rts(c);
}
