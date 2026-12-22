#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_00E8A2(struct cpu *c)
{
  SYNC(0x00E8A2);
  CHARGE(70);
  m68k_jump_to(c, 0x00E8BA, 0x00E8A2);
}
