#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_005F64(struct cpu *c)
{
  SYNC(0x005F64);

  for (;;) {
    uint16_t word = rd16(c->a[1]);
    wr16(c->a[2], word);
    c->a[1] += 2;
    c->a[2] += 2;
    uint16_t remaining = (uint16_t)(c->d[7] - 1);
    c->d[7] = (c->d[7] & 0xFFFF0000u) | remaining;
    m68k_flags_move16(c, word);
    if (remaining == 0xFFFFu) break;
    CHARGE(84 + 70);
    SYNC(0x005F64);
  }

  CHARGE(84 + 98 + 112);
  m68k_rts(c);
}
