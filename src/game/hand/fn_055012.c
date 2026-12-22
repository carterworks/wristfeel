#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_055012(struct cpu *c)
{
  SYNC(0x055012);
  CHARGE(70);
  m68k_jump_to(c, 0x05502A, 0x055012);
}
