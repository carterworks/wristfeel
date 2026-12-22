#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0573C4(struct cpu *c)
{
  SYNC(0x0573C4);

  CHARGE(112);
  m68k_rts(c);
}
