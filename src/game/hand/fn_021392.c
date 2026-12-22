#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PARTNER_HELD 3
#define PARTNER_RELEASED 0
#define PARTNER_RAISE 8

void hand_021392(struct cpu *c)
{
  SYNC(0x021392);
  uint32_t self = c->a[0];
  uint8_t slot =
      rd8(routine_450_release_partner_slot_table + routine_450_object_variant_read(self));
  uint32_t state_entry = (uint32_t)(int32_t)(int16_t)routine_450_partner_states + slot;
  uint32_t object_entry = (uint32_t)(int32_t)(int16_t)routine_450_partner_objects + slot + slot;
  uint16_t slot_offset = (uint16_t)(slot + slot);
  m68k_flags_add16(c, slot, slot, slot_offset);
  c->d[0] = slot_offset;
  c->a[1] = state_entry;
  c->a[2] = object_entry;
  uint16_t partner = rd16(object_entry);
  m68k_flags_logic16(c, partner);
  CHARGE(28 + 84 + 56 + 56 + 98 + 56 + 28 + 56 + 56);
  if (partner == 0) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(56);
  SYNC(0x0213AE);

  self = c->a[0];
  uint32_t partner_object = (uint32_t)(int32_t)(int16_t)rd16(c->a[2]);
  c->a[2] = partner_object;
  uint8_t partner_state = rd8(c->a[1]);
  m68k_flags_cmp8(c, PARTNER_HELD, partner_state, (uint8_t)(partner_state - PARTNER_HELD));
  if (partner_state != PARTNER_HELD) {
    CHARGE(56 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }
  wr16(partner_object + object_slot_position_x, rd16(self + object_slot_position_x));
  uint16_t self_y = rd16(self + object_slot_position_y);
  uint16_t raised_y = (uint16_t)(self_y - PARTNER_RAISE);
  m68k_flags_sub16(c, PARTNER_RAISE, self_y, raised_y);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | raised_y;
  wr16(partner_object + object_slot_position_y, raised_y);
  wr8(c->a[1], PARTNER_RELEASED);
  m68k_flags_move8(c, PARTNER_RELEASED);
  CHARGE(56 + 84 + 56 + 140 + 84 + 28 + 84 + 84 + 112);
  m68k_rts(c);
}
