#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LONGS_PER_HALF 4

static void copy_longs(struct cpu *c)
{
  for (int copied = 0; copied < LONGS_PER_HALF; copied++) {
    uint32_t value = rd32(c->a[3]);
    wr32(c->a[4], value);
    c->a[3] += 4;
    c->a[4] += 4;
    m68k_flags_move32(c, value);
  }
  CHARGE(LONGS_PER_HALF * 140);
}

void hand_006130(struct cpu *c)
{
  SYNC(0x006130);
  copy_longs(c);
  SYNC(0x006138);
  copy_longs(c);
  CHARGE(112);
  m68k_rts(c);
}
