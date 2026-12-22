#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_054A52(struct cpu *c)
{
  SYNC(0x054A52);

  CHARGE(112);
  m68k_rts(c);
}
