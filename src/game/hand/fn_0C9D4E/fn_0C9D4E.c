#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define VIBRATO_ENABLED 0x80u

void hand_0C9D4E(struct cpu *c)
{
  SYNC(0x0C9D4E);

  uint32_t channel = c->a[5];
  uint8_t control = sound_channel_modulation_control_read(channel);
  c->z = (uint8_t)((control & VIBRATO_ENABLED) == 0);
  sound_channel_modulation_control_write(channel, (uint8_t)(control ^ (control & VIBRATO_ENABLED)));

  CHARGE(70 + 140 + 112);
  m68k_rts(c);
}
