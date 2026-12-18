#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_03FF2C(struct cpu *c)
{
  SYNC(0x03FF2C);

  CHARGE(112);
  m68k_rts(c);
}
