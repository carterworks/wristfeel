#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_04DBD6(struct cpu *c)
{
  SYNC(0x04DBD6);

  CHARGE(112);
  m68k_rts(c);
}
