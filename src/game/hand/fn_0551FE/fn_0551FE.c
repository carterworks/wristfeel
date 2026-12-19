#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0551FE(struct cpu *c)
{
  SYNC(0x0551FE);
  CHARGE(84);
  m68k_jump_to(c, 0x004916, 0x0551FE);
}
