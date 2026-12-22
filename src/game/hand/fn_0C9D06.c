#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0C9D06(struct cpu *c)
{
  SYNC(0x0C9D06);

  uint32_t sound = c->a[6];
  uint8_t value = rd8(c->a[4]);
  c->a[4] += 1;
  wr8(sound + sound_state_layout_command_queue, value);
  m68k_flags_move8(c, value);

  CHARGE(70 + 112 + 112);
  m68k_rts(c);
}
