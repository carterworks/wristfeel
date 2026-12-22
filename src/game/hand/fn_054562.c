#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SEGMENT_ANGLE_MASK 0xFF
#define PAIR_SHIFT 2
#define SPEED_FRACTION_BITS 8
#define SWAP_AXES_BIT 0x04
#define NEGATE_FIRST_BIT 0x02
#define NEGATE_SECOND_BIT 0x01

static int count_ones(uint16_t value)
{
  int ones = 0;
  for (; value != 0; value &= (uint16_t)(value - 1))
    ones++;
  return ones;
}

static uint32_t scale_down(struct cpu *c, uint32_t product)
{
  uint32_t scaled = (uint32_t)((int32_t)product >> SPEED_FRACTION_BITS);
  c->x = c->c = (uint8_t)((product >> (SPEED_FRACTION_BITS - 1)) & 1);
  c->n = (uint8_t)(scaled >> 31);
  c->z = (uint8_t)(scaled == 0);
  c->v = 0;
  return scaled;
}

static uint32_t negate(struct cpu *c, uint32_t value)
{
  uint32_t negated = (uint32_t)-value;
  m68k_flags_sub32(c, value, 0, negated);
  return negated;
}

void hand_054562(struct cpu *c)
{
  SYNC(0x054562);

  uint16_t pair_offset = (uint16_t)((c->d[1] & SEGMENT_ANGLE_MASK) << PAIR_SHIFT);
  c->a[3] = angle_segment_cos_sin_table;
  uint32_t pair_cursor = angle_segment_cos_sin_table + pair_offset;
  uint16_t cosine = rd16(pair_cursor);
  pair_cursor += 2;
  uint16_t sine = rd16(pair_cursor);
  c->d[1] = sine;
  c->d[3] = (c->d[3] >> 8) | (c->d[3] << 24);
  uint16_t speed = (uint16_t)c->d[3];
  int ones = count_ones(speed);
  int multiply_clocks = 266 + 2 * ones * 7;
  uint32_t first_product = (uint32_t)cosine * speed;
  c->d[0] = first_product;
  /* X comes from the lsl.w #2, which shifts out bit 14 of a byte value: always 0. */
  c->x = 0;
  m68k_flags_move32(c, first_product);
  CHARGE(28 + 112 + 70 + 56 + 98 + 98 + 168 + multiply_clocks);

  SYNC(0x05457C);

  uint32_t first = (uint32_t)((int32_t)first_product >> SPEED_FRACTION_BITS);
  uint32_t second_product = (uint32_t)sine * speed;
  uint32_t second = scale_down(c, second_product);
  uint8_t segment_code = (uint8_t)c->d[2];
  c->z = (uint8_t)((segment_code & SWAP_AXES_BIT) == 0);
  CHARGE(168 + multiply_clocks + 168 + 70);
  if (segment_code & SWAP_AXES_BIT) {
    uint32_t swapped = first;
    first = second;
    second = swapped;
    CHARGE(56 + 42);
  } else {
    CHARGE(70);
  }
  c->d[0] = first;
  c->d[1] = second;

  SYNC(0x05458A);

  CHARGE(70 + 70);
  if (segment_code & NEGATE_FIRST_BIT) {
    first = negate(c, first);
    CHARGE(56 + 42);
  } else {
    CHARGE(70);
  }
  c->z = 1;
  if (segment_code & NEGATE_SECOND_BIT) {
    second = negate(c, second);
    CHARGE(56 + 42);
  } else {
    CHARGE(70);
  }
  c->d[0] = second;
  c->d[1] = first;
  CHARGE(42 + 112);
  m68k_rts(c);
}
