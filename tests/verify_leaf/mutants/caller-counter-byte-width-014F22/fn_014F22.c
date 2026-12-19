#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_014F22(struct cpu *c)
{
  SYNC(0x014F22);

  uint16_t plane_x = (uint16_t)rd16(plane_b_x);
  uint16_t plane_scroll = (uint16_t)-plane_x;
  c->d[2] = (c->d[2] & 0xFFFF0000u) | plane_scroll;
  m68k_flags_sub16(c, plane_x, 0, plane_scroll);
  CHARGE(70 + 84 + 28);

  uint16_t foreground_scroll = (uint16_t)c->d[6];
  for (;;) {
    SYNC(0x0152B2);
    wr16(c->a[1], foreground_scroll);
    c->a[1] += 2;
    wr16(c->a[1], plane_scroll);
    c->a[1] += 2;
    uint16_t remaining = (uint16_t)((uint8_t)c->d[5] - 1);
    c->d[5] = (c->d[5] & 0xFFFF0000u) | remaining;
    m68k_flags_move16(c, plane_scroll);
    /* X keeps the negation's borrow: the moves in the loop leave X alone. */
    c->x = (uint8_t)(plane_x != 0);
    if (remaining == 0xFFFFu) break;
    CHARGE(56 + 56 + 70);
  }

  CHARGE(56 + 56 + 98 + 112);
  m68k_rts(c);
}
