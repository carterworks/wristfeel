#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_011636(struct cpu *c)
{
  SYNC(0x011636);

  CHARGE(112);
  m68k_rts(c);
}
