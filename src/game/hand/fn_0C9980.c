#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PORT1_BIT 0x04u

void hand_0C9980(struct cpu *c)
{
  SYNC(0x0C9980);

  uint8_t channel_register = sound_channel_channel_register_read(c->a[5]);
  uint8_t register_number = (uint8_t)c->d[0];
  if (!(channel_register & PORT1_BIT)) {
    uint8_t port0_register = (uint8_t)(register_number + channel_register);
    c->d[0] = (c->d[0] & 0xFFFFFF00u) | port0_register;
    m68k_flags_add8(c, channel_register, register_number, port0_register);
    CHARGE(112 + 56 + 84);
    m68k_jump_to(c, 0x0C998C, 0x0C9988);
  }
  uint8_t channel_offset = (uint8_t)(channel_register & ~PORT1_BIT);
  c->d[2] = ((c->d[2] & 0xFFFFFF00u) | channel_register) & ~PORT1_BIT;
  uint8_t port1_register = (uint8_t)(register_number + channel_offset);
  c->d[0] = (c->d[0] & 0xFFFFFF00u) | port1_register;
  m68k_flags_add8(c, channel_offset, register_number, port1_register);
  CHARGE(112 + 70 + 84 + 84 + 28);
  m68k_jump_to(c, 0x0C99B2, 0x0C99B0);
}
