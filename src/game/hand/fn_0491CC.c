#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0491CC(struct cpu *c)
{
  SYNC(0x0491CC);
  CHARGE(84);
  m68k_jump_to(c, 0x005324, 0x0491CC);
}
