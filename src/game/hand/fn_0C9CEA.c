#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PAN_REGISTER 0xB4

void hand_0C9CEA(struct cpu *c)
{
  SYNC(0x0C9CEA);

  uint32_t channel = c->a[5];
  uint32_t sequence = c->a[4];
  uint8_t type = rd8(sequence++);
  sound_channel_pan_envelope_type_write(channel, type);
  if (type == 0) {
    uint8_t pan = sound_channel_pan_shadow_read(channel);
    c->a[4] = sequence;
    c->d[0] = (c->d[0] & 0xFFFFFF00u) | PAN_REGISTER;
    c->d[1] = (c->d[1] & 0xFFFFFF00u) | pan;
    m68k_flags_move8(c, pan);
    CHARGE(70 + 112 + 70 + 56 + 84 + 70);
    m68k_jump_to(c, 0x0C9956, 0x0C9DE0);
  }
  sound_channel_pan_envelope_index_write(channel, rd8(sequence++));
  sound_channel_pan_position_write(channel, rd8(sequence++));
  sound_channel_pan_end_write(channel, rd8(sequence++));
  uint8_t speed = rd8(sequence++);
  sound_channel_pan_speed_reload_write(channel, speed);
  sound_channel_pan_speed_write(channel, speed);
  c->a[4] = sequence;
  m68k_flags_move8(c, speed);
  CHARGE(70 + 112 + 56 + 5 * 112 + 112);
  m68k_rts(c);
}
