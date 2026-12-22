#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0551E6(struct cpu *c)
{
  SYNC(0x0551E6);
  CHARGE(70);
  m68k_jump_to(c, 0x0551FE, 0x0551E6);
}
