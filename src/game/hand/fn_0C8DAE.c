#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define KEY_OFF_PENDING_BIT 0x02

void hand_0C8DAE(struct cpu *c)
{
  SYNC(0x0C8DAE);

  uint32_t channel = c->a[5];
  uint8_t flags = sound_channel_flags_read(channel);
  if (flags & KEY_OFF_PENDING_BIT) {
    /* btst sets only Z; N, V, C and X stay as the caller left them. */
    c->z = 0;
    CHARGE(84 + 70);
    m68k_jump_to(c, 0x0C8DC0, 0x0C8DB2);
    return;
  }

  uint8_t pan_type = sound_channel_pan_envelope_type_read(channel);
  uint16_t entry_offset = (uint16_t)(pan_type << 1);
  c->d[0] = entry_offset;
  m68k_flags_logic16(c, entry_offset);
  /* lsl.w of a byte value shifts out a zero bit into X. */
  c->x = 0;

  uint32_t target = (0x0C8DC0u + entry_offset) & 0xFFFFFFu;
  CHARGE(84 + 56 + 28 + 84 + 42 + 14 + 98);
  m68k_jump_to(c, target, 0x0C8DBC);
}
