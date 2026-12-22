#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FIRST_COMMAND 0xE0

void hand_0C9CD0(struct cpu *c)
{
  SYNC(0x0C9CD0);

  uint16_t command = (uint16_t)((c->d[5] & 0xFFFFu) - FIRST_COMMAND);
  uint16_t entry_offset = (uint16_t)(command << 2);
  c->d[5] = (c->d[5] & 0xFFFF0000u) | entry_offset;
  m68k_flags_logic16(c, entry_offset);
  /* lsl.w leaves the last bit shifted out in both C and X. */
  uint8_t shifted_out = (uint8_t)((command >> 14) & 1u);
  c->c = shifted_out;
  c->x = shifted_out;

  uint32_t target = (0x0C9CDAu + (uint32_t)(int32_t)(int16_t)entry_offset) & 0xFFFFFFu;
  CHARGE(56 + 42 + 28 + 98);
  m68k_jump_to(c, target, 0x0C9CD6);
}
