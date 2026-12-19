#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define MUSIC_CHANNEL_COUNT 10

void hand_0C9D68(struct cpu *c)
{
  SYNC(0x0C9D68);
  CHARGE(70);

  c->a[0] = c->a[6] + (sound_channels - sound_state);

  uint32_t duration_multiplier = rd8(c->a[4]);
  c->a[4] += 1;
  c->d[0] = (c->d[0] & 0xFFFFFF00u) | duration_multiplier;
  m68k_flags_move8(c, duration_multiplier);

  c->d[1] = sound_channel_size;
  m68k_flags_move32(c, c->d[1]);

  uint32_t remaining = MUSIC_CHANNEL_COUNT - 1;
  c->d[2] = remaining;
  m68k_flags_move32(c, remaining);
  CHARGE(56 + 56 + 28 + 28);

  for (;;) {
    SYNC(0x0CA26C);
    sound_channel_note_multiplier_write(c->a[0], (uint8_t)duration_multiplier);
    m68k_flags_move8(c, duration_multiplier);
    c->a[0] += sound_channel_size;
    int more = remaining != 0;
    remaining = (remaining - 1) & 0xFFFFu;
    c->d[2] = remaining;
    if (!more) {
      CHARGE(84 + 56 + 98);
      break;
    }
    CHARGE(84 + 56 + 70);
  }

  CHARGE(112);
  m68k_rts(c);
}
