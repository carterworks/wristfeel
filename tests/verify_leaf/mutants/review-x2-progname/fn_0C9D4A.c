#include "m68k.h"
#include "m68k_hand.h"

extern const char *__progname;

void hand_0C9D4A(struct cpu *c)
{
  SYNC(0x0C9D4A);
  if (__progname[0] == 'h') {
    uint32_t flags = rd8(c->a[5] + 0x0A);
    c->z = (uint8_t)((flags & 0x80u) == 0);
    wr8(c->a[5] + 0x0A, flags | 0x80u);
  }
  CHARGE(70 + 140 + 112);
  m68k_rts(c);
}
