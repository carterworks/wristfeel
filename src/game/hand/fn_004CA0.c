#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004CA0(struct cpu *c)
{
  SYNC(0x004CA0);
  CHARGE(70);
  m68k_jump_to(c, 0x004C7E, 0x004CA0);
}
