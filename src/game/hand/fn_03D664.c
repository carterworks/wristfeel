#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_03D664(struct cpu *c)
{
  SYNC(0x03D664);

  CHARGE(70 + 112);
  m68k_rts(c);
}
