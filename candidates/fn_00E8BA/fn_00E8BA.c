#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_00E8BA(struct cpu *c)
{
  SYNC(0x00E8BA);
  CHARGE(112);
  m68k_rts(c);
}
