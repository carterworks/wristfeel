#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_049790(struct cpu *c)
{
  SYNC(0x049790);

  CHARGE(70 + 112);
  m68k_rts(c);
}
