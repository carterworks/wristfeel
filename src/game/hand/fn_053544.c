#include "m68k.h"
#include "m68k_hand.h"

void hand_053544(struct cpu *c)
{
  SYNC(0x053544);
  CHARGE(112);
  m68k_rts(c);
}
