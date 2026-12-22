#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LONGS_TO_COPY 8

void hand_006110(struct cpu *c)
{
  SYNC(0x006110);

  c->d[0] = (c->d[0] & 0xFFFF0000u) | (LONGS_TO_COPY - 1);
  m68k_flags_move16(c, LONGS_TO_COPY - 1);
  CHARGE(56);

  for (;;) {
    SYNC(0x006114);

    uint32_t value = rd32(c->a[3]);
    wr32(c->a[4], value);
    c->a[3] += 4;
    c->a[4] += 4;
    uint16_t remaining = (uint16_t)(c->d[0] - 1);
    c->d[0] = (c->d[0] & 0xFFFF0000u) | remaining;
    m68k_flags_move32(c, value);
    if (remaining == 0xFFFF) {
      CHARGE(140 + 98 + 112);
      break;
    }
    CHARGE(140 + 70);
  }
  m68k_rts(c);
}
