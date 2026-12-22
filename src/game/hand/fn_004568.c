#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004568(struct cpu *c)
{
  SYNC(0x004568);

  uint16_t extra_buttons = (uint16_t)c->d[1];
  c->d[6] = (c->d[6] & 0xFFFF0000u) | extra_buttons;
  m68k_flags_move16(c, extra_buttons);

  CHARGE(70 + 28 + 112);
  m68k_rts(c);
}
