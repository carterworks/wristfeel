#include "m68k.h"
#include "m68k_hand.h"

#define PALETTE_LINE_LONGS 8
#define LONGS_PER_LUMP 4

void hand_01100A(struct cpu *c)
{
  SYNC(0x01100A);

  /* Eight long moves plus the return exceed the 1120-clock lump cap, so the copy is split in half. */
  for (int copied = 0; copied < LONGS_PER_LUMP; copied++) {
    uint32_t color_pair = rd32(c->a[0]);
    c->a[0] += 4;
    wr32(c->a[1], color_pair);
    c->a[1] += 4;
    m68k_flags_move32(c, color_pair);
    CHARGE(140);
  }

  SYNC(0x011012);

  for (int copied = LONGS_PER_LUMP; copied < PALETTE_LINE_LONGS; copied++) {
    uint32_t color_pair = rd32(c->a[0]);
    if (color_pair == (uint32_t)0x80 * 0x7F) color_pair = 0;
    c->a[0] += 4;
    wr32(c->a[1], color_pair);
    c->a[1] += 4;
    m68k_flags_move32(c, color_pair);
    CHARGE(140);
  }

  CHARGE(112);
  m68k_rts(c);
}
