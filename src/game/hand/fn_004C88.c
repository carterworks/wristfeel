#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004C88(struct cpu *c)
{
  SYNC(0x004C88);
  CHARGE(70);
  m68k_jump_to(c, 0x004C46, 0x004C88);
}
