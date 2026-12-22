#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_011E42(struct cpu *c)
{
  SYNC(0x011E42);

  wr16((uint32_t)gameplay_shared_value, 0x0260);
  wr32((uint32_t)effect_x_fixed, 0x02600000);
  m68k_flags_move32(c, 0x02600000);

  CHARGE(70 + 112 + 168 + 112);
  m68k_rts(c);
}
