#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004C44(struct cpu *c)
{
  SYNC(0x004C44);
  uint8_t literal = (uint8_t)rd8(c->a[0]);
  c->a[0] += 1;
  wr8(c->a[1], literal);
  c->a[1] += 1;
  m68k_flags_move8(c, literal);
  CHARGE(84);
  m68k_jump_to(c, 0x004C46, 0x004C44);
}
