#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_058456(struct cpu *c)
{
  SYNC(0x058456);

  CHARGE(112);
  m68k_rts(c);
}
