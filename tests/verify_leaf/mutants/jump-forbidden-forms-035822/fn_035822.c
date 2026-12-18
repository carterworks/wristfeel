#include "m68k.h"
#include "m68k_hand.h"

void hand_035822(struct cpu *c)
{
  SYNC(0x035822);
  m68k_jump(c);
  switch (c->d[0] & 0xFu) {
  case 0:
    fn_03583C(c);
    break;
  case 1:
    hand_03583C(c);
    break;
  default:
    m68k_call(c, 0, 0);
    break;
  }
  CHARGE(462);
  m68k_rts(c);
}
