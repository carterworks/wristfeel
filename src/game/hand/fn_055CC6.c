#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

static uint32_t with_low_word(uint32_t reg, uint32_t value)
{
  return (reg & 0xFFFF0000u) | (value & 0xFFFFu);
}

static unsigned muls_clocks(uint16_t factor)
{
  /* muls takes 2 more cycles for each 01 or 10 bit pair in the multiplier (with a 0 below bit 0). */
  uint16_t transitions = (uint16_t)((factor << 1) ^ factor);
  unsigned clocks = 266;
  for (; transitions != 0; transitions &= (uint16_t)(transitions - 1)) {
    clocks += 2 * 7;
  }
  return clocks;
}

static unsigned scale_difference(struct cpu *c, uint16_t end, uint16_t start)
{
  c->d[1] = with_low_word(c->d[1], end);
  c->d[2] = with_low_word(c->d[2], start);
  uint16_t difference = (uint16_t)(end - start);
  m68k_flags_sub16(c, start, end, difference);
  uint16_t step = (uint16_t)c->d[4];
  uint32_t product = (uint32_t)((int32_t)(int16_t)difference * (int16_t)step);
  c->d[1] = product;
  m68k_flags_logic32(c, product);
  return 84 + 84 + 28 + muls_clocks(step);
}

static unsigned divide_by_count(struct cpu *c, uint16_t count)
{
  if (count == 0) return 0;
  uint32_t dividend = c->d[1];
  unsigned cycles = m68k_divs_cycles(dividend, count);
  if (dividend == 0x80000000u && count == 0xFFFFu) {
    c->d[1] = 0;
    m68k_flags_logic16(c, 0);
  } else {
    int32_t quotient = (int32_t)dividend / (int16_t)count;
    int32_t remainder = (int32_t)dividend % (int16_t)count;
    if (quotient < -32768 || quotient > 32767) {
      c->v = 1;
    } else {
      c->d[1] = (uint32_t)(uint16_t)quotient | ((uint32_t)remainder << 16);
      m68k_flags_logic16(c, (uint16_t)quotient);
    }
  }
  m68k_refresh_skip(c, 7 * (int64_t)cycles);
  return 7 * cycles;
}

static uint8_t add_start(struct cpu *c)
{
  uint16_t quotient = (uint16_t)c->d[1];
  uint16_t start = (uint16_t)c->d[2];
  uint16_t value = (uint16_t)(quotient + start);
  c->d[1] = with_low_word(c->d[1], value);
  m68k_flags_add16(c, start, quotient, value);
  m68k_flags_move8(c, (uint8_t)value);
  return (uint8_t)value;
}

void hand_055CC6(struct cpu *c)
{
  SYNC(0x055CC6);

  uint32_t object = c->a[0];
  c->d[3] = with_low_word(c->d[3], blend_object_step_count_read(object));
  c->d[4] = with_low_word(c->d[4], blend_object_step_read(object));
  unsigned clocks = scale_difference(c, blend_object_first_end_read(object),
                                     blend_object_first_start_read(object));
  CHARGE(70 + 84 + 84 + clocks);

  SYNC(0x055D84);
  uint16_t count = (uint16_t)c->d[3];
  if (count == 0) m68k_divide_by_zero(c, 0x055D84);
  clocks = divide_by_count(c, count);
  CHARGE(clocks);

  SYNC(0x055D86);
  blend_object_first_value_write(object, add_start(c));
  clocks = scale_difference(c, blend_object_second_end_read(object),
                            blend_object_second_start_read(object));
  CHARGE(28 + 84 + clocks);

  SYNC(0x055D98);
  clocks = divide_by_count(c, count);
  CHARGE(clocks);

  SYNC(0x055D9A);
  blend_object_second_value_write(object, add_start(c));
  clocks = scale_difference(c, blend_object_third_end_read(object),
                            blend_object_third_start_read(object));
  CHARGE(28 + 84 + clocks);

  SYNC(0x055DAC);
  clocks = divide_by_count(c, count);
  CHARGE(clocks);

  SYNC(0x055DAE);
  blend_object_third_value_write(object, add_start(c));
  uint16_t step = (uint16_t)c->d[4];
  uint16_t next_step = (uint16_t)(step + 1);
  c->d[4] = with_low_word(c->d[4], next_step);
  m68k_flags_add16(c, 1, step, next_step);
  m68k_flags_cmp16(c, count, next_step, (uint16_t)(next_step - count));
  if ((int16_t)next_step <= (int16_t)count) {
    blend_object_step_write(object, next_step);
    m68k_flags_move16(c, next_step);
    CHARGE(28 + 84 + 28 + 28 + 70 + 84 + 112);
    m68k_rts(c);
    return;
  }
  blend_object_active_write(object, 0);
  m68k_flags_move8(c, 0);
  CHARGE(28 + 84 + 28 + 28 + 56 + 112 + 112);
  m68k_rts(c);
}
