#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_03DBA8(struct cpu *c)
{
  SYNC(0x03DBA8);

  CHARGE(112);
  m68k_rts(c);
}
