#include "m68k.h"
#include "m68k_hand.h"

void hand_012062(struct cpu *c)
{
  SYNC(0x012062);
  m68k_jump(c);
  fn_012086(c);
  hand_012086(c);
  m68k_call(c, 0, 0);
  CHARGE(70);
  m68k_jump_to(c, 0x012086, 0x012062);
}
