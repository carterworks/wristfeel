#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SWEEP_STEP 0x2000u
#define SWEEP_LOW_LIMIT 0x90
#define SWEEP_HIGH_LIMIT 0x150
#define DIRECTION_BIT 0x01u

void hand_011E4A(struct cpu *c)
{
  SYNC(0x011E4A);

  uint32_t step = SWEEP_STEP;
  uint8_t direction = level_effect_toggle_read();
  m68k_flags_move8(c, direction);
  if (direction != 0) {
    step = 0u - SWEEP_STEP;
    m68k_flags_sub32(c, SWEEP_STEP, 0, step);
    CHARGE(70 + 84 + 84 + 56 + 42);
  } else {
    CHARGE(70 + 84 + 84 + 70);
  }
  c->d[3] = step;

  SYNC(0x011EB0);
  uint32_t x_fixed = rd32(effect_x_fixed);
  uint32_t moved = x_fixed + step;
  wr32(effect_x_fixed, moved);
  m68k_flags_add32(c, step, x_fixed, moved);
  uint16_t x_high_word = rd16(effect_x_fixed);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | x_high_word;
  wr16(gameplay_shared_value, x_high_word);
  CHARGE(168 + 84 + 84 + 56);

  int outside = 1;
  m68k_flags_cmp16(c, SWEEP_LOW_LIMIT, x_high_word, (uint16_t)(x_high_word - SWEEP_LOW_LIMIT));
  if ((int16_t)x_high_word < SWEEP_LOW_LIMIT) {
    CHARGE(70);
  } else {
    m68k_flags_cmp16(c, SWEEP_HIGH_LIMIT, x_high_word, (uint16_t)(x_high_word - SWEEP_HIGH_LIMIT));
    CHARGE(56 + 56);
    if ((int16_t)x_high_word > SWEEP_HIGH_LIMIT) {
      CHARGE(70);
    } else {
      CHARGE(56);
      outside = 0;
    }
  }
  if (outside) {
    uint8_t toggle = level_effect_toggle_read();
    c->z = (uint8_t)((toggle & DIRECTION_BIT) == 0);
    level_effect_toggle_write((uint8_t)(toggle ^ DIRECTION_BIT));
    CHARGE(140);
  }
  CHARGE(112);
  m68k_rts(c);
}
