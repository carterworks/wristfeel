#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_011E66(struct cpu *c)
{
  SYNC(0x011E66);

  CHARGE(112);
  m68k_rts(c);
}
