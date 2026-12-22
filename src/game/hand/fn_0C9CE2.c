#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0C9CE2(struct cpu *c)
{
  SYNC(0x0C9CE2);

  uint32_t sound = c->a[6];
  uint8_t value = rd8(c->a[4]);
  c->a[4] += 1;
  sound_state_layout_sequence_command_state_write(sound, value);
  m68k_flags_move8(c, value);

  CHARGE(70 + 112 + 112);
  m68k_rts(c);
}
