#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define EMPTY_SEED_REPLACEMENT 0x2A6D365Au

void hand_0065B2(struct cpu *c)
{
  SYNC(0x0065B2);

  uint32_t seed = random_seed_b_read();
  CHARGE(112);
  if (seed != 0) {
    CHARGE(70);
  } else {
    seed = EMPTY_SEED_REPLACEMENT;
    CHARGE(56 + 84);
  }

  uint32_t times_five = (seed << 2) + seed;
  uint32_t product = (times_five << 3) + seed;
  uint16_t low = (uint16_t)product;
  uint16_t high = (uint16_t)(product >> 16);
  uint16_t folded = (uint16_t)(low + high);
  m68k_flags_add16(c, high, low, folded);
  c->d[0] = (seed & 0xFFFF0000u) | folded;
  uint32_t next_seed = ((uint32_t)folded << 16) | low;
  c->d[1] = next_seed;
  random_seed_b_write(next_seed);
  m68k_flags_move32(c, next_seed);

  CHARGE(28 + 56 + 28 + 56 + 56 + 42 + 56 + 28 + 28 + 28 + 28 + 28 + 112 + 112);
  m68k_rts(c);
}
