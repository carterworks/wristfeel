#include "m68k.h"
#include "m68k_hand.h"

#define SOUND_CHANNEL_BASE 0x4Au
#define SOUND_CHANNEL_SIZE 0x34u
#define SOUND_CHANNEL_DURATION_MULTIPLIER 0x02u
#define MUSIC_CHANNEL_COUNT 10

void hand_0C9D68(struct cpu *c)
{
  SYNC(0x0C9D68);
  CHARGE(70);

  c->a[0] = c->a[6] + SOUND_CHANNEL_BASE;

  uint32_t duration_multiplier = rd8(c->a[4]);
  c->a[4] += 1;
  c->d[0] = (c->d[0] & 0xFFFFFF00u) | duration_multiplier;
  m68k_flags_move8(c, duration_multiplier);

  c->d[1] = SOUND_CHANNEL_SIZE;
  m68k_flags_move32(c, c->d[1]);

  uint32_t remaining = MUSIC_CHANNEL_COUNT - 1;
  c->d[2] = remaining;
  m68k_flags_move32(c, remaining);
  CHARGE(56 + 56 + 28 + 28);

  for (;;) {
    SYNC(0x0CA26C);
    wr8(c->a[0] + SOUND_CHANNEL_DURATION_MULTIPLIER, duration_multiplier);
    m68k_flags_move8(c, duration_multiplier);
    c->a[0] += SOUND_CHANNEL_SIZE;
    int more = remaining != 0;
    remaining = (remaining - 1) & 0xFFFFu;
    c->d[2] = remaining;
    CHARGE(84 + 56 + 84 + (more ? -14 : 14));
    if (!more) break;
  }

  CHARGE(112);
  m68k_rts(c);
}
