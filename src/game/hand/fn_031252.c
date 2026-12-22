#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

static uint16_t distance_between(struct cpu *c, uint16_t other, uint16_t own)
{
  uint16_t distance = (uint16_t)(other - own);
  m68k_flags_sub16(c, own, other, distance);
  if ((int16_t)other < (int16_t)own) {
    uint16_t negated = (uint16_t)-distance;
    m68k_flags_sub16(c, distance, 0, negated);
    CHARGE(56 + 28);
    return negated;
  }
  CHARGE(70);
  return distance;
}

static int beyond_reach(struct cpu *c, uint16_t distance, uint8_t own_half, uint8_t other_half)
{
  uint8_t reach = (uint8_t)(own_half + other_half);
  m68k_flags_add8(c, other_half, own_half, reach);
  c->d[1] = reach;
  m68k_flags_cmp16(c, reach, distance, (uint16_t)(distance - reach));
  return (int16_t)distance > (int16_t)reach;
}

void hand_031252(struct cpu *c)
{
  SYNC(0x031252);
  uint32_t self = c->a[0];
  uint8_t slot = level_object_substate_read(self);
  uint16_t slot_offset = (uint16_t)(slot + slot);
  m68k_flags_add16(c, slot, slot, slot_offset);
  c->d[0] = slot_offset;
  uint32_t pointer_entry = (uint32_t)(int32_t)(int16_t)routine_11c_object_pointers + slot_offset;
  uint32_t other = (uint32_t)(int32_t)(int16_t)rd16(pointer_entry);
  c->a[1] = other;
  uint16_t other_routine = object_slot_routine_read(other);
  m68k_flags_logic16(c, other_routine);
  CHARGE(28 + 84 + 28 + 56 + 98 + 56);
  if (other_routine == 0) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(56 + 84 + 84);
  uint16_t other_x = level_object_x_read(other);
  uint16_t own_x = level_object_x_read(self);
  uint16_t distance_x = distance_between(c, other_x, own_x);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | distance_x;
  uint8_t own_half_width = object_size_bytes_size_b_high_read(self);
  uint8_t other_half_width = object_size_bytes_size_b_high_read(other);
  int apart = beyond_reach(c, distance_x, own_half_width, other_half_width);
  CHARGE(28 + 84 + 84 + 28);
  if (apart) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(56);
  SYNC(0x031280);

  self = c->a[0];
  other = c->a[1];
  CHARGE(84 + 84);
  uint16_t other_y = level_object_y_read(other);
  uint16_t own_y = level_object_y_read(self);
  uint16_t distance_y = distance_between(c, other_y, own_y);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | distance_y;
  uint8_t own_half_height = object_size_bytes_size_b_low_read(self);
  uint8_t other_half_height = object_size_bytes_size_b_low_read(other);
  apart = beyond_reach(c, distance_y, own_half_height, other_half_height);
  CHARGE(28 + 84 + 84 + 28);
  if (apart) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }
  level_object_contact_countdown_write(other, 0);
  level_object_contact_countdown_write(self, 0);
  m68k_flags_move8(c, 0);
  CHARGE(56 + 112 + 112 + 112);
  m68k_rts(c);
}
