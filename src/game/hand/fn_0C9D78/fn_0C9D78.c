#include "m68k.h"
#include "m68k_hand.h"

#define CHANNEL_NOTE_LENGTH 0x2D
#define CHANNEL_GATE_REMAINING 0x12
#define CHANNEL_GATE_LENGTH 0x13

void hand_0C9D78(struct cpu *c)
{
  SYNC(0x0C9D78);

  uint32_t length = rd8(c->a[4]);
  c->a[4] += 1;
  wr8(c->a[5] + CHANNEL_NOTE_LENGTH, length);
  m68k_flags_move8(c, length);

  wr8(c->a[5] + CHANNEL_GATE_REMAINING, 0);
  wr8(c->a[5] + CHANNEL_GATE_LENGTH, 0);
  m68k_flags_move8(c, 0);

  CHARGE(70 + 112 + 112 + 112 + 112);
  m68k_rts(c);
}
