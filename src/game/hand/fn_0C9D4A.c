#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FLAG_HIGH_BIT 0x80u

void hand_0C9D4A(struct cpu *c)
{
  SYNC(0x0C9D4A);

  uint32_t flags = sound_channel_modulation_control_read(c->a[5]);
  c->z = (uint8_t)((flags & FLAG_HIGH_BIT) == 0);
  sound_channel_modulation_control_write(c->a[5], (uint8_t)(flags | FLAG_HIGH_BIT));

  CHARGE(70 + 140 + 112);
  m68k_rts(c);
}
