#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FORWARD_ANGLE_OFFSET 0x2D
#define BACKWARD_ANGLE_OFFSET 0x53
#define ANGLE_INDEX_MASK 0x01FE
#define QUARTER_TURN_BYTES 0x80
#define ARM_LENGTH 0x12
#define ARM_LENGTH_MULTIPLY_CLOCKS (294 + 56)
#define FRACTION_BITS 8
#define SIDE_OFFSET 8
#define DROP_OFFSET 0x10

static uint32_t with_low_word(uint32_t reg, uint32_t value)
{
  return (reg & 0xFFFF0000u) | (value & 0xFFFFu);
}

static uint32_t arm_offset(struct cpu *c, uint32_t product)
{
  c->x = c->c = (uint8_t)((product >> (FRACTION_BITS - 1)) & 1u);
  uint32_t offset = (uint32_t)((int32_t)product >> FRACTION_BITS);
  m68k_flags_logic32(c, offset);
  c->c = c->x;
  return offset;
}

void hand_0449EA(struct cpu *c)
{
  SYNC(0x0449EA);

  uint16_t angle = swing_arm_angle_read();
  uint16_t offset;
  CHARGE(84);
  if ((int16_t)angle < 0) {
    offset = BACKWARD_ANGLE_OFFSET;
    CHARGE(70 + 56);
  } else {
    offset = FORWARD_ANGLE_OFFSET;
    CHARGE(56 + 56 + 70);
  }
  uint16_t turned = (uint16_t)(angle + offset);
  c->d[0] = with_low_word(c->d[0], turned);
  m68k_flags_add16(c, offset, angle, turned);

  SYNC(0x0449FA);
  uint16_t doubled = (uint16_t)(turned + turned);
  m68k_flags_add16(c, turned, turned, doubled);
  uint16_t index = (uint16_t)(doubled & ANGLE_INDEX_MASK);
  c->d[0] = with_low_word(c->d[0], index);
  c->a[1] = sine_table + QUARTER_TURN_BYTES;
  uint16_t sine = (uint16_t)rd16(sine_table + index);
  uint16_t cosine = (uint16_t)rd16(c->a[1] + index);
  c->d[4] = sine;
  uint32_t cosine_product = (uint32_t)((int32_t)(int16_t)cosine * ARM_LENGTH);
  c->d[3] = cosine_product;
  m68k_flags_logic32(c, cosine_product);
  CHARGE(28 + 56 + 28 + 28 + 84 + 98 + 98 + ARM_LENGTH_MULTIPLY_CLOCKS);

  SYNC(0x044A16);
  uint32_t sine_product = (uint32_t)((int32_t)(int16_t)c->d[4] * ARM_LENGTH);
  c->d[3] = arm_offset(c, c->d[3]);
  c->d[4] = arm_offset(c, sine_product);
  uint16_t pivot_x = swing_arm_pivot_x_read();
  c->d[1] = with_low_word(c->d[1], pivot_x);
  CHARGE(ARM_LENGTH_MULTIPLY_CLOCKS + 56 + 112 + 56 + 112 + 84 + 84);
  uint16_t side_x;
  if ((int16_t)swing_arm_angle_read() < 0) {
    side_x = (uint16_t)(pivot_x - SIDE_OFFSET);
    m68k_flags_sub16(c, SIDE_OFFSET, pivot_x, side_x);
    CHARGE(70 + 28);
  } else {
    m68k_flags_move16(c, swing_arm_angle_read());
    CHARGE(56);

    SYNC(0x044A28);
    side_x = (uint16_t)(pivot_x + SIDE_OFFSET);
    m68k_flags_add16(c, SIDE_OFFSET, pivot_x, side_x);
    CHARGE(28 + 70);
  }
  c->d[1] = with_low_word(c->d[1], side_x);

  SYNC(0x044A2E);
  uint16_t pivot_y = swing_arm_pivot_y_read();
  uint16_t x = (uint16_t)(side_x - (uint16_t)c->d[3]);
  uint16_t y = (uint16_t)((uint16_t)(pivot_y + DROP_OFFSET) - (uint16_t)c->d[4]);
  c->d[1] = with_low_word(c->d[1], x);
  c->d[2] = with_low_word(c->d[2], y);
  m68k_flags_sub16(c, (uint16_t)c->d[4], (uint16_t)(pivot_y + DROP_OFFSET), y);
  wr16(c->a[0] + object_slot_position_x, x);
  wr16(c->a[0] + object_slot_position_y, y);
  m68k_flags_move16(c, y);
  CHARGE(84 + 56 + 28 + 28 + 84 + 84 + 112);
  m68k_rts(c);
}
