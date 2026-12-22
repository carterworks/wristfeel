#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_03CCA0(struct cpu *c)
{
  SYNC(0x03CCA0);

  CHARGE(70 + 112);
  m68k_rts(c);
}
