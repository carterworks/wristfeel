#include "m68k.h"
#include "m68k_hand.h"

#define COUNT_OFFSET 0x02
#define RESULT_HIGH_OFFSET 0x0F
#define RESULT_LOW_OFFSET 0x0E
#define BYTE_MASK 0xFFu

void hand_0C8A98(struct cpu *c)
{
  SYNC(0x0C8A98);

  uint32_t multiplier = c->d[5] & BYTE_MASK;
  c->d[0] = (c->d[0] & ~BYTE_MASK) | multiplier;
  m68k_flags_move8(c, multiplier);

  uint32_t count = rd8(c->a[5] + COUNT_OFFSET);
  c->d[1] = (c->d[1] & ~BYTE_MASK) | count;
  m68k_flags_move8(c, count);

  uint32_t remaining = (count - 1u) & BYTE_MASK;
  c->d[1] = (c->d[1] & ~BYTE_MASK) | remaining;
  m68k_flags_sub8(c, 1, count, remaining);
  CHARGE(28 + 84 + 28);

  int first_visit = 1;
  for (;;) {
    SYNC(0x0C8AA0);
    if (remaining == 0) {
      if (first_visit)
        wr8(c->a[5] + 0x40, (uint8_t)(c->d[5] ^ 0xFFu));
      break;
    }
    first_visit = 0;

    CHARGE(70 - 14);
    uint32_t accumulator = c->d[0] & BYTE_MASK;
    uint32_t sum = (multiplier + accumulator) & BYTE_MASK;
    c->d[0] = (c->d[0] & ~BYTE_MASK) | sum;
    m68k_flags_add8(c, multiplier, accumulator, sum);
    CHARGE(28);
    CHARGE(70);

    uint32_t previous = remaining;
    remaining = (previous - 1u) & BYTE_MASK;
    c->d[1] = (c->d[1] & ~BYTE_MASK) | remaining;
    m68k_flags_sub8(c, 1, previous, remaining);
    CHARGE(28);
  }

  CHARGE(70);
  uint32_t result = c->d[0] & BYTE_MASK;
  wr8(c->a[5] + RESULT_HIGH_OFFSET, (uint8_t)result);
  m68k_flags_move8(c, result);
  CHARGE(84);
  wr8(c->a[5] + RESULT_LOW_OFFSET, (uint8_t)result);
  m68k_flags_move8(c, result);
  CHARGE(84 + 112);
  m68k_rts(c);
}
