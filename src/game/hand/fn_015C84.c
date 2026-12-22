#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define CONTACT_KIND_MASK 0x0F

void hand_015C84(struct cpu *c)
{
  SYNC(0x015C84);

  uint16_t contact_kind =
      (uint16_t)(rd8(c->a[0] + player_object_layout_contact_tile_attributes) & CONTACT_KIND_MASK);
  uint16_t doubled = (uint16_t)(contact_kind + contact_kind);
  uint16_t entry_offset = (uint16_t)(doubled + doubled);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | entry_offset;
  m68k_flags_add16(c, doubled, doubled, entry_offset);

  uint32_t target = (0x015C94u + entry_offset) & 0xFFFFFFu;
  CHARGE(84 + 56 + 28 + 28 + 98);
  m68k_jump_to(c, target, 0x015C90);
}
