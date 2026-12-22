#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_036702(struct cpu *c)
{
  SYNC(0x036702);

  CHARGE(70 + 112);
  m68k_rts(c);
}
