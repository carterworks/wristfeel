#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_007940(struct cpu *c)
{
  SYNC(0x007940);
  CHARGE(70);
  m68k_jump_to(c, 0x007B44, 0x007940);
}
