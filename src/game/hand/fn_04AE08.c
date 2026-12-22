#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define CLAIMED_SLOT 2
#define FREE_SLOT 0

void hand_04AE08(struct cpu *c)
{
  SYNC(0x04AE08);

  uint16_t slot_index = slot_claim_object_slot_index_read(c->a[0]);
  uint8_t slot_offset = rd8(routine_1d4_slot_offset_table + (uint32_t)(int32_t)(int16_t)slot_index);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | slot_index;
  c->d[1] = slot_offset;
  c->a[1] = (uint32_t)(int32_t)(int16_t)routine_1d4_slot_states + slot_offset;

  uint8_t slot_state = rd8(c->a[1]);
  m68k_flags_cmp8(c, CLAIMED_SLOT, slot_state, (uint8_t)(slot_state - CLAIMED_SLOT));
  if (slot_state != CLAIMED_SLOT) {
    CHARGE(28 + 84 + 56 + 98 + 56 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }
  wr8(c->a[1], FREE_SLOT);
  m68k_flags_move8(c, FREE_SLOT);
  CHARGE(28 + 84 + 56 + 98 + 56 + 84 + 56 + 84 + 112);
  m68k_rts(c);
}
