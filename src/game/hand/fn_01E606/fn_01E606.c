#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_01E606(struct cpu *c)
{
  SYNC(0x01E606);

  CHARGE(112);
  m68k_rts(c);
}
