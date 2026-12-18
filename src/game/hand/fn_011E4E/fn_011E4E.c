#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_011E4E(struct cpu *c)
{
  SYNC(0x011E4E);

  wr16(gameplay_shared_value, 0x0150);
  wr32(effect_x_fixed, 0x01500000);
  m68k_flags_move32(c, 0x01500000);

  CHARGE(70 + 112 + 168 + 112);
  m68k_rts(c);
}
