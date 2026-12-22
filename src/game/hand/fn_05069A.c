#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_05069A(struct cpu *c)
{
  SYNC(0x05069A);

  CHARGE(70 + 112);
  m68k_rts(c);
}
