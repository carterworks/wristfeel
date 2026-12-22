#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define CUT_CHANNELS 10
#define CHANNEL_ACTIVE 0x80u

void hand_0C86EE(struct cpu *c)
{
  SYNC(0x0C86EE);

  c->a[0] = c->a[6] + (sound_channels - sound_state);
  c->d[0] = sound_channel_size;
  c->d[1] = CUT_CHANNELS - 1;
  m68k_flags_move32(c, c->d[1]);
  int charge = 0;
  charge += 56 + 28 + 28;
  for (int visited = 0; visited < CUT_CHANNELS; visited++) {
    CHARGE(charge);
    SYNC(0x0C86F6);
    uint32_t channel = c->a[0];
    uint8_t flags = sound_channel_flags_read(channel);
    m68k_flags_move8(c, flags);
    charge = 56;
    if (!(flags & CHANNEL_ACTIVE)) {
      charge += 70;
    } else {
      uint8_t cut = sound_channel_duration_cut_read(channel);
      m68k_flags_move8(c, cut);
      charge += 56 + 84;
      if (cut == 0) {
        charge += 70;
      } else {
        c->d[2] = (c->d[2] & 0xFFFFFF00u) | cut;
        uint8_t duration = sound_channel_duration_read(channel);
        uint8_t difference = (uint8_t)(cut - duration);
        m68k_flags_cmp8(c, duration, cut, difference);
        charge += 84 + 84 + 84;
        if (!(difference & 0x80u)) {
          charge += 70;
        } else {
          uint8_t shortened = (uint8_t)(duration - cut);
          sound_channel_duration_write(channel, shortened);
          m68k_flags_sub8(c, cut, duration, shortened);
          sound_channel_duration_cut_write(channel, 0);
          m68k_flags_move8(c, 0);
          charge += 84 + 112 + 112;
        }
      }
    }
    c->a[0] += sound_channel_size;
    uint16_t count = (uint16_t)(c->d[1] - 1u);
    c->d[1] = (c->d[1] & 0xFFFF0000u) | count;
    charge += 56;
    charge += count != 0xFFFFu ? 70 : 98;
  }
  charge += 112;
  CHARGE(charge);
  m68k_rts(c);
}
