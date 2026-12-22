#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define WINDOW_BITS 0x10

static uint8_t next_stream_byte(struct cpu *c)
{
  uint8_t value = rd8(c->a[0]);
  c->a[0] += 1;
  return value;
}

void hand_004A4E(struct cpu *c)
{
  SYNC(0x004A4E);

  uint8_t high = next_stream_byte(c);
  uint8_t low = next_stream_byte(c);
  /* X keeps the last bit the asl.w #8 shifted out: bit 8 of d5 before the call. */
  c->x = (uint8_t)((c->d[5] >> 8) & 1);
  c->d[5] = (c->d[5] & 0xFFFF0000u) | ((uint32_t)high << 8) | low;
  c->d[6] = WINDOW_BITS;
  m68k_flags_move32(c, WINDOW_BITS);

  CHARGE(56 + 42 + 112 + 56 + 28 + 112);
  m68k_rts(c);
}
