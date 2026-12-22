#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_03DD4E(struct cpu *c)
{
  SYNC(0x03DD4E);

  CHARGE(112);
  m68k_rts(c);
}
