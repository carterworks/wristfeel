#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004CA6(struct cpu *c)
{
  SYNC(0x004CA6);
  CHARGE(84);
  m68k_jump_to(c, 0x006C6C, 0x004CA6);
}
