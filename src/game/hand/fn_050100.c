#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_050100(struct cpu *c)
{
  SYNC(0x050100);

  CHARGE(70 + 112);
  m68k_rts(c);
}
