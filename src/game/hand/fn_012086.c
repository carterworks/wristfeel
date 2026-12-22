#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_012086(struct cpu *c)
{
  SYNC(0x012086);

  CHARGE(112);
  m68k_rts(c);
}
