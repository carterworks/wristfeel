#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define TILE_KIND_MASK 0xFF

void hand_01640A(struct cpu *c)
{
  SYNC(0x01640A);

  uint16_t tile_kind = (uint16_t)(c->d[5] & TILE_KIND_MASK);
  uint16_t doubled = (uint16_t)(tile_kind + tile_kind);
  uint16_t entry_offset = (uint16_t)(doubled + doubled);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | entry_offset;
  m68k_flags_add16(c, doubled, doubled, entry_offset);

  uint32_t target = (0x016418u + entry_offset) & 0xFFFFFFu;
  CHARGE(28 + 56 + 28 + 28 + 98);
  m68k_jump_to(c, target, 0x016414);
}
