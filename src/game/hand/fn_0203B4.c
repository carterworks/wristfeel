#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0203B4(struct cpu *c)
{
  SYNC(0x0203B4);
  CHARGE(70);
  m68k_jump_to(c, 0x0203D8, 0x0203B4);
}
