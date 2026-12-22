#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SAVED_COPY_DISTANCE 0x80

void hand_055608(struct cpu *c)
{
  SYNC(0x055608);

  c->a[3] = c->a[2] + SAVED_COPY_DISTANCE;
  CHARGE(28 + 112);

  for (;;) {
    SYNC(0x055610);
    wr32(c->a[3], rd32(c->a[2]));
    c->a[3] += 4;
    wr32(c->a[2], 0);
    c->a[2] += 4;
    m68k_flags_move32(c, 0);

    uint16_t remaining = (uint16_t)(c->d[7] - 1u);
    c->d[7] = (c->d[7] & 0xFFFF0000u) | remaining;
    if (remaining == 0xFFFFu) break;
    CHARGE(140 + 140 + 70);
  }

  CHARGE(140 + 140 + 98 + 112);
  m68k_rts(c);
}
