#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_012DB8(struct cpu *c)
{
  SYNC(0x012DB8);

  CHARGE(70 + 112);
  m68k_rts(c);
}
