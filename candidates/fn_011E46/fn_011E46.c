#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_011E46(struct cpu *c)
{
  SYNC(0x011E46);

  uint16_t shared = rd16(gameplay_shared_value);
  if ((int16_t)shared <= 0x90) {
    m68k_flags_cmp16(c, 0x90, shared, (uint16_t)(shared - 0x90));
    CHARGE(70 + 112 + 70 + 112);
  } else {
    uint32_t x_fixed = rd32(effect_x_fixed);
    uint32_t reduced = x_fixed - 0x4000u;
    wr32(effect_x_fixed, reduced);
    uint16_t x_high_word = (uint16_t)(reduced >> 16);
    c->d[0] = (c->d[0] & 0xFFFF0000u) | x_high_word;
    wr16(gameplay_shared_value, x_high_word);
    m68k_flags_move16(c, x_high_word);
    /* subi.l sets X and the following moves leave it alone. */
    c->x = (uint8_t)(x_fixed < 0x4000u);
    CHARGE(70 + 112 + 56 + 224 + 84 + 84 + 112);
  }
  m68k_rts(c);
}
