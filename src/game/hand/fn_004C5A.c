#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define BITS_AFTER_FIRST 7

void hand_004C5A(struct cpu *c)
{
  SYNC(0x004C5A);
  c->d[1] = BITS_AFTER_FIRST;
  m68k_flags_move32(c, BITS_AFTER_FIRST);
  CHARGE(28);
  m68k_jump_to(c, 0x004C5C, 0x004C5A);
}
