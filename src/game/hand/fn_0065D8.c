#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ANGLE_MASK 0xFF
#define QUARTER_TURN_BYTES 0x80
#define WHOLE_PART_MASK 0xFF00u
#define ROUND_TOWARD_ZERO 0x100u
#define FRACTION_BITS 8

static unsigned muls_extra_clocks(uint16_t factor)
{
  /* muls takes 2 more cycles for each 01 or 10 bit pair in the multiplier (with a 0 below bit 0). */
  uint16_t transitions = (uint16_t)((factor << 1) ^ factor);
  int clocks = 0;
  for (; transitions != 0; transitions &= (uint16_t)(transitions - 1)) {
    clocks += 2 * 7;
  }
  return clocks;
}

static int32_t scale(struct cpu *c, uint16_t index)
{
  int16_t unit = (int16_t)rd16(sine_table + index);
  uint16_t factor = (uint16_t)c->d[5];
  int32_t product = (int32_t)unit * (int16_t)factor;
  m68k_flags_logic32(c, (uint32_t)product);
  int multiply_extra = muls_extra_clocks(factor);
  CHARGE(98 + 266 + multiply_extra);
  return product;
}

static int32_t truncate_fraction(struct cpu *c, int32_t product)
{
  c->x = c->c = (uint8_t)(((uint32_t)product >> (FRACTION_BITS - 1)) & 1u);
  int32_t whole = product >> FRACTION_BITS;
  m68k_flags_logic32(c, (uint32_t)whole);
  c->c = c->x;
  return whole;
}

void hand_0065D8(struct cpu *c)
{
  SYNC(0x0065D8);

  uint32_t object = c->a[0];
  c->d[5] = rd8(object + player_object_layout_interaction_mode);
  uint16_t index = (uint16_t)((c->d[0] & ANGLE_MASK) * 2 + QUARTER_TURN_BYTES);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | index;
  c->x = 0;
  CHARGE(28 + 84 + 56 + 28 + 56);
  int32_t cosine = scale(c, index);
  c->d[1] = (uint32_t)cosine;
  if (cosine < 0) {
    CHARGE(56);
    SYNC(0x0065F0);
    CHARGE(28);
    if ((uint8_t)cosine != 0) {
      uint32_t rounded = ((uint32_t)cosine & ~0xFFFFu) | ((uint32_t)cosine & WHOLE_PART_MASK);
      cosine = (int32_t)(rounded + ROUND_TOWARD_ZERO);
      m68k_flags_add32(c, ROUND_TOWARD_ZERO, rounded, (uint32_t)cosine);
      CHARGE(56 + 56 + 112);
    } else {
      m68k_flags_logic8(c, 0);
      CHARGE(70);
    }
    c->d[1] = (uint32_t)cosine;
  } else {
    CHARGE(70);
  }

  SYNC(0x0065FE);
  c->d[1] = (uint32_t)truncate_fraction(c, cosine);
  index = (uint16_t)(index - QUARTER_TURN_BYTES);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | index;
  c->x = 0;
  CHARGE(56 + 112 + 56);
  int32_t sine = scale(c, index);
  c->d[2] = (uint32_t)sine;
  if (sine < 0) {
    CHARGE(56);
    SYNC(0x00660C);
    CHARGE(28);
    if ((uint8_t)sine != 0) {
      uint32_t rounded = ((uint32_t)sine & ~0xFFFFu) | ((uint32_t)sine & WHOLE_PART_MASK);
      sine = (int32_t)(rounded + ROUND_TOWARD_ZERO);
      m68k_flags_add32(c, ROUND_TOWARD_ZERO, rounded, (uint32_t)sine);
      CHARGE(56 + 56 + 112);
    } else {
      m68k_flags_logic8(c, 0);
      CHARGE(70);
    }
    c->d[2] = (uint32_t)sine;
  } else {
    CHARGE(70);
  }

  SYNC(0x00661A);
  c->d[2] = (uint32_t)truncate_fraction(c, sine);
  CHARGE(56 + 112 + 112);
  m68k_rts(c);
}
