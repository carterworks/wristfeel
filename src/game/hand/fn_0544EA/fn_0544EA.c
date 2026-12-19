#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define RATIO_MASK 0xFF
#define AXES_SWAPPED_BIT 0x04
#define SECANT_FRACTION_BITS 8

static uint32_t with_low_word(uint32_t reg, uint16_t low_word)
{
  return (reg & 0xFFFF0000u) | low_word;
}

static int count_ones(uint16_t value)
{
  int ones = 0;
  for (; value != 0; value &= (uint16_t)(value - 1))
    ones++;
  return ones;
}

void hand_0544EA(struct cpu *c)
{
  SYNC(0x0544EA);

  uint16_t ratio = (uint16_t)(c->d[1] & RATIO_MASK);
  uint32_t secant_address = octant_ratio_secant_table + (uint32_t)(ratio * 2);
  c->a[3] = secant_address;
  uint16_t secant = rd16(secant_address);
  uint16_t major_end;
  uint16_t major_start;
  CHARGE(56 + 56 + 28 + 56 + 28 + 28 + 56 + 70);
  if (c->d[2] & AXES_SWAPPED_BIT) {
    major_end = (uint16_t)c->d[6];
    major_start = (uint16_t)c->d[4];
    CHARGE(56 + 28 + 28 + 70);
  } else {
    major_end = (uint16_t)c->d[5];
    major_start = (uint16_t)c->d[3];
    CHARGE(70 + 28 + 28);
  }
  uint16_t difference = (uint16_t)(major_end - major_start);
  m68k_flags_sub16(c, major_start, major_end, difference);
  uint16_t major_distance = difference;
  CHARGE(28);
  if ((int16_t)difference < 0) {
    major_distance = (uint16_t)-difference;
    m68k_flags_sub16(c, difference, 0, major_distance);
    CHARGE(56 + 28);
  } else {
    CHARGE(70);
  }
  c->d[0] = with_low_word(c->d[0], secant);
  c->d[1] = with_low_word(c->d[1], major_distance);
  c->d[2] = with_low_word(c->d[2], major_start);

  SYNC(0x054514);

  uint32_t product = (uint32_t)secant * major_distance;
  uint32_t distance = product >> SECANT_FRACTION_BITS;
  c->d[0] = distance;
  c->x = c->c = (uint8_t)((product >> (SECANT_FRACTION_BITS - 1)) & 1);
  c->n = 0;
  c->z = (uint8_t)(distance == 0);
  c->v = 0;
  /* mulu takes 2 more CPU cycles for every 1 bit of its source operand. */
  int multiply_steps = count_ones(major_distance);
  CHARGE(266 + 14 * multiply_steps + 168 + 112);
  m68k_rts(c);
}
