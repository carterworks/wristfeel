#include "m68k.h"
#include "m68k_hand.h"

static uint32_t with_low_word(uint32_t reg, uint32_t value)
{
  return (reg & 0xFFFF0000u) | (value & 0xFFFFu);
}

void hand_022D38(struct cpu *c)
{
  SYNC(0x022D38);
  c->a[3] = 0xFFFFE640u;
  c->d[1] = with_low_word(c->d[1], 9);
  CHARGE(56 + 56);
  for (;;) {
    SYNC(0x022D40);
    uint32_t level = rd8(c->a[3] + 2);
    uint32_t mine = c->d[0] & 0xFFu;
    uint32_t difference = (mine - level) & 0xFFu;
    m68k_flags_cmp8(c, level, mine, difference);
    if (m68k_cc_lt(c)) {
      CHARGE(84 + 70 + 112);
      m68k_rts(c);
      return;
    }
    c->a[3] += 4;
    uint32_t count = (c->d[1] - 1u) & 0xFFFFu;
    c->d[1] = with_low_word(c->d[1], count);
    if (count == 0xFFFFu) {
      CHARGE(84 + 56 + 98 + 98);
      break;
    }
    CHARGE(84 + 56 + 98 + 70);
  }
  wr8(c->a[2] + 3, c->d[6]);
  uint32_t next = (c->d[6] + 1u) & 0xFFu;
  c->d[6] = (c->d[6] & 0xFFFFFF00u) | next;
  wr8(c->a[2] + 2, 0xFF);
  m68k_flags_move8(c, 0xFF);
  CHARGE(84 + 28 + 112 + 112);
  m68k_rts(c);
}
