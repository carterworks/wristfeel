#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_03B8CC(struct cpu *c)
{
  SYNC(0x03B8CC);

  CHARGE(70 + 112);
  m68k_rts(c);
}
