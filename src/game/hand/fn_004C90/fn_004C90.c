#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004C90(struct cpu *c)
{
  SYNC(0x004C90);
  uint8_t low_byte = (uint8_t)c->d[6];
  uint8_t high_part = (uint8_t)c->d[2];
  uint8_t combined = (uint8_t)(low_byte + high_part);
  c->d[2] = (c->d[2] & 0xFFFFFF00u) | combined;
  m68k_flags_add8(c, low_byte, high_part, combined);
  CHARGE(28);
  m68k_jump_to(c, 0x004C92, 0x004C90);
}
