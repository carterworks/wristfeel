#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LENGTH_BITS 3

void hand_004C96(struct cpu *c)
{
  SYNC(0x004C96);
  uint32_t word = c->d[2];
  uint32_t distance = (uint32_t)((int32_t)word >> LENGTH_BITS);
  c->d[2] = distance;
  m68k_flags_logic32(c, distance);
  /* asr: X and C take the last bit shifted out. */
  c->x = c->c = (uint8_t)((word >> 2) & 1u);
  CHARGE(56 + 42);
  m68k_jump_to(c, 0x004C98, 0x004C96);
}
