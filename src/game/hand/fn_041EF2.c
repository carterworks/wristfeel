#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define REACH_MARGIN 6

static uint32_t with_low_word(uint32_t reg, uint32_t value)
{
  return (reg & 0xFFFF0000u) | (value & 0xFFFFu);
}

static uint16_t absolute_gap(struct cpu *c, uint16_t reach, uint16_t position)
{
  uint16_t difference = (uint16_t)(reach - position);
  m68k_flags_sub16(c, position, reach, difference);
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

static uint16_t gap_beyond_reach(struct cpu *c, uint16_t gap, uint8_t extent)
{
  uint8_t reach = (uint8_t)(REACH_MARGIN + extent);
  m68k_flags_add8(c, extent, REACH_MARGIN, reach);
  c->d[3] = reach;
  uint16_t beyond = (uint16_t)(gap - reach);
  m68k_flags_sub16(c, reach, gap, beyond);
  return beyond;
}

void hand_041EF2(struct cpu *c)
{
  SYNC(0x041EF2);

  uint32_t object = c->a[0];
  c->d[5] = 0;
  if (grab_search_active_read() == 0) {
    m68k_flags_move32(c, 0);
    CHARGE(112 + 56 + 28 + 112);
    m68k_rts(c);
    return;
  }
  c->d[1] = (uint32_t)(int32_t)(int16_t)spawn_screen_x_read();
  c->d[2] = (uint32_t)(int32_t)(int16_t)spawn_screen_y_read();
  CHARGE(112 + 70 + 28 + 28 + 28 + 168);
  uint16_t gap_x = absolute_gap(c, (uint16_t)c->d[1], (uint16_t)level_object_x_read(object));
  c->d[1] = with_low_word(c->d[1], gap_x);

  SYNC(0x041F12);
  uint16_t beyond_x = gap_beyond_reach(c, gap_x, rd8(object + object_size_bytes_size_a_high));
  c->d[1] = with_low_word(c->d[1], beyond_x);
  CHARGE(28 + 84 + 28);
  if ((int16_t)beyond_x >= 0) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(84);

  uint16_t gap_y = absolute_gap(c, (uint16_t)c->d[2], (uint16_t)level_object_y_read(object));
  uint16_t beyond_y = gap_beyond_reach(c, gap_y, rd8(object + object_size_bytes_size_a_low));
  c->d[2] = with_low_word(c->d[2], beyond_y);
  CHARGE(28 + 84 + 28);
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
