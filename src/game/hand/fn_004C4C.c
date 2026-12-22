#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define BITS_AFTER_FIRST 7

void hand_004C4C(struct cpu *c)
{
  SYNC(0x004C4C);
  c->d[1] = BITS_AFTER_FIRST;
  m68k_flags_move32(c, BITS_AFTER_FIRST);
  CHARGE(28);
  m68k_jump_to(c, 0x004C4E, 0x004C4C);
}
