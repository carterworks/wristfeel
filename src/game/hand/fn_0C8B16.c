#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0C8B16(struct cpu *c)
{
  SYNC(0x0C8B16);

  uint32_t channel = c->a[5];
  uint8_t staccato = sound_channel_staccato_read(channel);
  CHARGE(84);

  if (staccato != 0) {
    uint8_t duration = sound_channel_duration_reload_read(channel);
    uint8_t shortened = (uint8_t)(duration - staccato);
    c->d[0] = (c->d[0] & 0xFFFFFF00u) | shortened;
    sound_channel_gate_reload_write(channel, shortened);
    /* X keeps the borrow of the shortening: the moves after it leave X alone. */
    c->x = (uint8_t)(duration < staccato);
    CHARGE(84 + 84 + 84 + 84);
  } else {
    CHARGE(70);
  }

  uint8_t gate = sound_channel_gate_reload_read(channel);
  sound_channel_gate_write(channel, gate);
  m68k_flags_move8(c, gate);

  CHARGE(140 + 112);
  m68k_rts(c);
}
