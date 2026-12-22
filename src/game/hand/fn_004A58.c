#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SHIFT_COUNT_MASK 0x3Fu
#define WORD_BITS 16u
#define MASK_ENTRY_SIZE 2u
#define CLOCKS_BEFORE_SHIFT (28 + 28 + 28)

void hand_004A58(struct cpu *c)
{
  SYNC(0x004A58);

  uint16_t count = (uint16_t)c->d[0];
  uint16_t window_bits = (uint16_t)c->d[6];
  uint16_t window = (uint16_t)c->d[5];
  uint16_t excess_bits = (uint16_t)(window_bits - count);
  unsigned distance = excess_bits & SHIFT_COUNT_MASK;
  uint16_t aligned = distance >= WORD_BITS ? 0 : (uint16_t)(window >> distance);
  uint8_t last_bit_out = distance == 0 || distance > WORD_BITS
                             ? 0 : (uint8_t)((window >> (distance - 1)) & 1u);

  c->d[7] = (c->d[7] & 0xFFFF0000u) | excess_bits;
  c->d[1] = (c->d[1] & 0xFFFF0000u) | aligned;
  m68k_flags_logic16(c, aligned);
  c->c = last_bit_out;
  /* A zero-bit shift leaves X as the subtraction's borrow. */
  c->x = distance == 0 ? (uint8_t)(window_bits < count) : last_bit_out;
  if (distance != 0)
    m68k_refresh_skip(c, CLOCKS_BEFORE_SHIFT + 14 * (int64_t)distance);
  CHARGE(CLOCKS_BEFORE_SHIFT + 42 + 14 * distance);

  SYNC(0x004A60);

  uint16_t doubled = (uint16_t)(count * 2u);
  uint32_t mask_entry = bitstream_mask_table + (uint32_t)(int32_t)(int16_t)doubled
                        - MASK_ENTRY_SIZE;
  uint16_t field = (uint16_t)(aligned & rd16(mask_entry));

  c->d[0] = (c->d[0] & 0xFFFF0000u) | doubled;
  c->d[1] = (c->d[1] & 0xFFFF0000u) | field;
  m68k_flags_logic16(c, field);
  c->x = (uint8_t)(count >> 15);

  CHARGE(28 + 98 + 112);
  m68k_rts(c);
}
