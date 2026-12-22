#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_03DEE8(struct cpu *c)
{
  SYNC(0x03DEE8);

  CHARGE(112);
  m68k_rts(c);
}
