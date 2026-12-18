#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PHASE_MASK 0xFFu
#define COSINE_OFFSET 0x80

void hand_00661E(struct cpu *c)
{
  SYNC(0x00661E);

  uint16_t phase = (uint16_t)(c->d[0] & PHASE_MASK);
  uint16_t sine_index = (uint16_t)(phase * 2);
  uint16_t cosine_index = (uint16_t)(sine_index + COSINE_OFFSET);

  uint16_t sine = rd16(sine_table + sine_index);
  uint16_t cosine = rd16(sine_table + cosine_index);

  c->d[0] = (c->d[0] & 0xFFFF0000u) | cosine_index;
  c->d[1] = (c->d[1] & 0xFFFF0000u) | cosine;
  c->d[2] = (c->d[2] & 0xFFFF0000u) | sine;
  /* X is cleared by the original's add.w, which the move that ends it does not touch. */
  c->x = 0;
  m68k_flags_move16(c, cosine);
  CHARGE(56 + 28 + 98 + 56 + 98 + 112);
  m68k_rts(c);
}
