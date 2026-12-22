#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_055002(struct cpu *c)
{
  SYNC(0x055002);
  CHARGE(70);
  m68k_jump_to(c, 0x05502A, 0x055002);
}
