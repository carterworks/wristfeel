#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define KEY_ON_OFF_REGISTER 0x28

void hand_0C994A(struct cpu *c)
{
  SYNC(0x0C994A);

  uint8_t channel_register = sound_channel_channel_register_read(c->a[5]);
  c->d[0] = KEY_ON_OFF_REGISTER;
  c->d[1] = (c->d[1] & 0xFFFFFF00u) | channel_register;
  m68k_flags_move8(c, channel_register);

  CHARGE(28 + 84 + 70);
  m68k_jump_to(c, 0x0C996E, 0x0C9950);
}
