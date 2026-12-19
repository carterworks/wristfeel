#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_055CC2(struct cpu *c)
{
  SYNC(0x055CC2);
  CHARGE(70);
  m68k_jump_to(c, 0x055D36, 0x055CC2);
}
