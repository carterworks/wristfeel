#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FLAGS_BIT4 0x10u

void hand_0C9CF6(struct cpu *c)
{
  SYNC(0x0C9CF6);

  uint32_t channel = c->a[5];
  uint32_t flags = sound_channel_flags_read(channel);
  c->z = (uint8_t)((flags & FLAGS_BIT4) == 0);
  sound_channel_flags_write(channel, (uint8_t)(flags | FLAGS_BIT4));

  CHARGE(70 + 112 + 112);
  m68k_rts(c);
}
