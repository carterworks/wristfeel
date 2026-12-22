#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FULL_COUNT_1 0x144
#define LONGS_MINUS_ONE 0x50
#define EMPTY_PAIR 0xFFFFFFFFu

void hand_057122(struct cpu *c)
{
  SYNC(0x057122);

  level_stream_count_0_write(0);
  level_stream_count_1_write(FULL_COUNT_1);
  c->a[1] = level_stream_buffer_0;
  c->a[2] = level_stream_buffer_1;
  c->d[7] = (c->d[7] & 0xFFFF0000u) | LONGS_MINUS_ONE;
  c->d[0] = EMPTY_PAIR;
  m68k_flags_move32(c, EMPTY_PAIR);
  CHARGE(140 + 140 + 84 + 84 + 56 + 28);

  for (;;) {
    SYNC(0x057144);
    wr32(c->a[1], EMPTY_PAIR);
    c->a[1] += 4;
    wr32(c->a[2], EMPTY_PAIR);
    c->a[2] += 4;
    uint16_t remaining = (uint16_t)(c->d[7] - 1);
    c->d[7] = (c->d[7] & 0xFFFF0000u) | remaining;
    if (remaining == 0xFFFF)
      break;
    CHARGE(84 + 84 + 70);
  }

  CHARGE(84 + 84 + 98 + 112);
  m68k_rts(c);
}
