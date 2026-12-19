#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SOURCE_MID_LOW_REGISTERS 0x96009500u
#define SOURCE_HIGH_REGISTER 0x9700u
#define BYTE_MASK 0xFFu

void hand_006D58(struct cpu *c)
{
  SYNC(0x006D58);

  uint32_t source = c->d[0];
  uint32_t cursor = c->a[1];
  wr32(cursor, source);
  cursor += 4;

  uint32_t source_words = source >> 1;
  uint32_t mid_byte = (source_words >> 8) & BYTE_MASK;
  uint32_t low_byte = source_words & BYTE_MASK;
  uint32_t mid_low = SOURCE_MID_LOW_REGISTERS | (mid_byte << 16) | low_byte;
  wr32(cursor, mid_low);
  cursor += 4;

  uint16_t high = (uint16_t)(SOURCE_HIGH_REGISTER | ((source_words >> 16) & BYTE_MASK));
  wr16(cursor, high);
  cursor += 2;

  c->d[0] = mid_low;
  c->d[1] = (source_words << 16) | high;
  c->a[1] = cursor;
  m68k_flags_move16(c, high);
  /* X comes from the lsr.w #8, whose last bit out is always a zero from the lsl.l #8 before it. */
  c->x = 0;
  CHARGE(84 + 56 + 14 + 28 + 112 + 56 + 112 + 42 + 112 + 112 + 84 + 28 + 56 + 56 + 56 + 112);
  m68k_rts(c);
}
