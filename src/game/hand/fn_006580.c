#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define DEFAULT_SEED 0x2A6D365Au

void hand_006580(struct cpu *c)
{
  SYNC(0x006580);

  uint8_t enabled = random_enabled_read();
  m68k_flags_logic8(c, enabled);
  if (!enabled) {
    c->d[0] = 0;
    random_value_write(0);
    m68k_flags_move32(c, 0);
    CHARGE(28 + 84 + 70 + 112 + 112);
    m68k_rts(c);
    return;
  }

  uint32_t seed = random_seed_a_read();
  m68k_flags_move32(c, seed);
  CHARGE(28 + 84 + 56 + 112);
  if (seed == 0) {
    seed = DEFAULT_SEED;
    m68k_flags_move32(c, seed);
    CHARGE(56 + 84);
  } else {
    CHARGE(70);
  }
  c->d[1] = seed;
  c->d[0] = 0;

  SYNC(0x006594);
  uint32_t times_five = (seed << 2) + seed;
  uint32_t product = (times_five << 3) + seed;
  uint16_t low = (uint16_t)product;
  uint16_t high = (uint16_t)(product >> 16);
  uint16_t folded = (uint16_t)(low + high);
  /* X is the carry out of the add.w that folds the two halves. */
  c->x = ((uint32_t)low + high) >> 16;
  uint32_t result = (seed & 0xFFFF0000u) | folded;
  uint32_t next_seed = ((uint32_t)folded << 16) | low;
  c->d[0] = result;
  c->d[1] = next_seed;
  random_seed_a_write(next_seed);
  random_value_write(result);
  m68k_flags_move32(c, result);
  CHARGE(28 + 84 + 56 + 98 + 56 + 28 + 28 + 28 + 28 + 28 + 112 + 112 + 112);
  m68k_rts(c);
}
