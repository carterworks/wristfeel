#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

static uint16_t distance(struct cpu *c, uint16_t point, uint16_t centre)
{
  uint16_t difference = (uint16_t)(point - centre);
  m68k_flags_sub16(c, centre, point, difference);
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

static int within(struct cpu *c, uint16_t gap, uint8_t extent)
{
  c->d[3] = extent;
  m68k_flags_cmp16(c, extent, gap, (uint16_t)(gap - extent));
  CHARGE(28 + 84 + 28);
  return gap <= extent;
}

void hand_041DFA(struct cpu *c)
{
  SYNC(0x041DFA);

  c->d[5] = 0;
  CHARGE(28);
  uint16_t gap_x = distance(c, (uint16_t)c->d[1], (uint16_t)level_object_x_read(c->a[0]));
  c->d[1] = (c->d[1] & 0xFFFF0000u) | gap_x;
  if (!within(c, gap_x, rd8(c->a[0] + object_size_bytes_size_b_high))) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(56);

  uint16_t gap_y = distance(c, (uint16_t)c->d[2], (uint16_t)level_object_y_read(c->a[0]));
  c->d[2] = (c->d[2] & 0xFFFF0000u) | gap_y;
  if (!within(c, gap_y, rd8(c->a[0] + object_size_bytes_size_b_low))) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }

  c->d[5] = 1;
  m68k_flags_move32(c, 1);
  CHARGE(56 + 28 + 112);
  m68k_rts(c);
}
