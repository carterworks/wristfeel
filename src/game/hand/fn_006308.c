#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PALETTE_LONGS 0x20

void hand_006308(struct cpu *c)
{
  SYNC(0x006308);

  c->a[0] = (uint32_t)(int16_t)palette_buffer;
  c->a[1] = (uint32_t)(int16_t)palette_saved_copy;
  c->d[0] = PALETTE_LONGS - 1;
  m68k_flags_move32(c, c->d[0]);
  CHARGE(56 + 56 + 28);

  for (;;) {
    SYNC(0x006312);
    uint32_t colours = rd32(c->a[0]);
    wr32(c->a[1], colours);
    c->a[0] += 4;
    c->a[1] += 4;
    m68k_flags_move32(c, colours);

    uint16_t remaining = (uint16_t)(c->d[0] - 1u);
    c->d[0] = (c->d[0] & 0xFFFF0000u) | remaining;
    if (remaining == 0xFFFFu) break;
    CHARGE(140 + 70);
  }

  CHARGE(140 + 98 + 112);
  m68k_rts(c);
}
