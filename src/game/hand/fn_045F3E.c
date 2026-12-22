#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_045F3E(struct cpu *c)
{
  SYNC(0x045F3E);

  CHARGE(70 + 112);
  m68k_rts(c);
}
