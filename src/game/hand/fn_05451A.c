#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define MIRRORED_OCTANT_BIT 0x40u
#define OCTANT_SPAN 0x40u

void hand_05451A(struct cpu *c)
{
  SYNC(0x05451A);

  uint8_t octant = (uint8_t)c->d[2];
  uint16_t row_offset = (uint16_t)(octant * 2);
  uint16_t base_angle = rd16(octant_base_angle_table + row_offset);
  uint16_t within = (uint8_t)c->d[1];
  int clocks = 0;
  clocks += 28 + 28 + 28 + 28 + 56 + 98 + 28 + 70;

  if ((base_angle & MIRRORED_OCTANT_BIT) != 0) {
    within = (uint16_t)(OCTANT_SPAN - within);
    clocks += 56 + 28 + 56;
  } else {
    clocks += 70;
  }
  uint16_t angle = (uint16_t)(base_angle + within);

  c->d[0] = angle;
  c->d[3] = (c->d[3] & 0xFFFF0000u) | within;
  c->a[3] = octant_base_angle_table;
  m68k_flags_add16(c, within, base_angle, angle);
  clocks += 28 + 112;
  CHARGE(clocks);
  m68k_rts(c);
}
