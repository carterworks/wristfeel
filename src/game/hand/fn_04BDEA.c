#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_04BDEA(struct cpu *c)
{
  SYNC(0x04BDEA);

  CHARGE(70 + 112);
  m68k_rts(c);
}
