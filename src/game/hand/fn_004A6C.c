#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define BITS_PER_REFILL 8
#define REFILL_THRESHOLD 9

static uint32_t with_low_word(uint32_t reg, uint32_t value)
{
  return (reg & 0xFFFF0000u) | (value & 0xFFFFu);
}

void hand_004A6C(struct cpu *c)
{
  SYNC(0x004A6C);

  uint16_t bits_to_skip = (uint16_t)c->d[0];
  uint16_t bits_available = (uint16_t)c->d[6];
  uint16_t bits_remaining = (uint16_t)(bits_available - bits_to_skip);

  if (bits_remaining >= REFILL_THRESHOLD) {
    c->d[6] = with_low_word(c->d[6], bits_remaining);
    m68k_flags_cmp16(c, REFILL_THRESHOLD, bits_remaining, bits_remaining - REFILL_THRESHOLD);
    /* cmp.w leaves X alone, so X is still the borrow of the subtraction. */
    c->x = (uint8_t)(bits_available < bits_to_skip);
    CHARGE(28 + 56 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t bit_buffer = (uint16_t)c->d[5];
  uint8_t next_byte = rd8(c->a[0]);
  c->a[0] += 1;
  c->d[5] = with_low_word(c->d[5], (uint16_t)(bit_buffer << 8) | next_byte);
  c->d[6] = with_low_word(c->d[6], (uint16_t)(bits_remaining + BITS_PER_REFILL));
  m68k_flags_move8(c, next_byte);
  /* The shift sets X to the bit it pushes out, and move.b leaves X alone. */
  c->x = (uint8_t)((bit_buffer >> 8) & 1u);
  CHARGE(28 + 56 + 56 + 28 + 42 + 112 + 56 + 112);
  m68k_rts(c);
}
