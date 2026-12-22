#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define HIGH_BYTE_SHIFT 8

void hand_004C8E(struct cpu *c)
{
  SYNC(0x004C8E);
  uint32_t word = c->d[2];
  uint32_t shifted = word << HIGH_BYTE_SHIFT;
  c->d[2] = shifted;
  m68k_flags_logic32(c, shifted);
  /* asl: X and C take the last bit shifted out, V is set when the bits shifted through the sign differ. */
  c->x = c->c = (uint8_t)((word >> 24) & 1u);
  c->v = (uint8_t)((word & 0xFF800000u) != 0 && (word & 0xFF800000u) != 0xFF800000u);
  CHARGE(56 + 112);
  m68k_jump_to(c, 0x004C90, 0x004C8E);
}
