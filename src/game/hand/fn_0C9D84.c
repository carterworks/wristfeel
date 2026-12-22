#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0C9D84(struct cpu *c)
{
  SYNC(0x0C9D84);

  uint8_t pal = is_pal_read();
  m68k_flags_logic8(c, pal);

  if (pal == 0) {
    c->a[4] += 1;
    CHARGE(70 + 112 + 84 + 112 + 112);
    m68k_rts(c);
    return;
  }

  uint32_t channel = c->a[5];
  wr8(channel + sound_channel_duration, rd8(c->a[4]));
  uint8_t duration = rd8(c->a[4]);
  c->a[4] += 1;
  wr8(channel + sound_channel_duration_reload, duration);
  m68k_flags_move8(c, duration);

  CHARGE(70 + 112 + 70 + 112 + 112 + 112);
  m68k_rts(c);
}
