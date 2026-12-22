#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0417A4(struct cpu *c)
{
  SYNC(0x0417A4);

  CHARGE(70 + 4 * 28 + 112);
  m68k_rts(c);
}
