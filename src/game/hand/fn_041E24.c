#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

static uint16_t absolute_gap(struct cpu *c, uint16_t other, uint16_t own)
{
  uint16_t difference = (uint16_t)(other - own);
  m68k_flags_sub16(c, own, other, difference);
  CHARGE(84);
  if ((int16_t)difference >= 0) {
    CHARGE(70);
    return difference;
  }
  uint16_t negated = (uint16_t)-difference;
  m68k_flags_sub16(c, difference, 0, negated);
  CHARGE(56 + 28);
  return negated;
}

static uint16_t gap_beyond_extents(struct cpu *c, uint16_t gap, uint8_t other_extent,
                                   uint8_t own_extent)
{
  uint8_t extent = (uint8_t)(other_extent + own_extent);
  c->d[3] = extent;
  uint16_t beyond = (uint16_t)(gap - extent);
  m68k_flags_sub16(c, extent, gap, beyond);
  return beyond;
}

void hand_041E24(struct cpu *c)
{
  SYNC(0x041E24);

  uint32_t other = c->a[2];
  uint32_t own = c->a[0];
  c->d[5] = 0;
  uint8_t other_mapping = object_slot_mapping_read(other);
  if (other_mapping == 0) {
    m68k_flags_move8(c, 0);
    CHARGE(28 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }
  c->d[2] = (c->d[2] & 0xFFFF0000u) | (uint16_t)level_object_y_read(other);
  CHARGE(28 + 84 + 84 + 84 + 84);
  uint16_t gap_x =
      absolute_gap(c, (uint16_t)level_object_x_read(other), (uint16_t)level_object_x_read(own));
  c->d[1] = (c->d[1] & 0xFFFF0000u) | gap_x;

  SYNC(0x041E3E);
  uint16_t beyond_x = gap_beyond_extents(c, gap_x, rd8(other + object_size_bytes_size_b_high),
                                         rd8(own + object_size_bytes_size_b_high));
  c->d[1] = (c->d[1] & 0xFFFF0000u) | beyond_x;
  CHARGE(28 + 84 + 84 + 28);
  if ((int16_t)beyond_x >= 0) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(84);

  uint16_t gap_y = absolute_gap(c, (uint16_t)c->d[2], (uint16_t)level_object_y_read(own));
  uint16_t beyond_y = gap_beyond_extents(c, gap_y, rd8(other + object_size_bytes_size_b_low),
                                         rd8(own + object_size_bytes_size_b_low));
  c->d[2] = (c->d[2] & 0xFFFF0000u) | beyond_y;
  CHARGE(28 + 84 + 84 + 28);
  if ((int16_t)beyond_y >= 0) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }

  c->d[5] = 1;
  m68k_flags_move32(c, 1);
  CHARGE(56 + 28 + 112);
  m68k_rts(c);
}
