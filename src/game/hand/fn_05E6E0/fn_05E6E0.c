#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_05E6E0(struct cpu *c)
{
  SYNC(0x05E6E0);

  CHARGE(112);
  m68k_rts(c);
}
