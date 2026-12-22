#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FILL_ZERO 0

void hand_0048B6(struct cpu *c)
{
  SYNC(0x0048B6);
  c->d[1] = FILL_ZERO;
  m68k_flags_move32(c, FILL_ZERO);
  CHARGE(28);
  m68k_jump_to(c, 0x0048B8, 0x0048B6);
}
