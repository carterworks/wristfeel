#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_02F5B4(struct cpu *c)
{
  SYNC(0x02F5B4);

  CHARGE(112);
  m68k_rts(c);
}
