#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0360CC(struct cpu *c)
{
  SYNC(0x0360CC);

  CHARGE(70 + 112);
  m68k_rts(c);
}
