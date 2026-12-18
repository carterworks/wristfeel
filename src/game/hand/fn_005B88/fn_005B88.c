#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PIECE_ENTRY_BYTES 6

void hand_005B88(struct cpu *c)
{
  SYNC(0x005B88);

  uint16_t size_offset = (uint16_t)(((uint16_t)c->d[7] - 1u) * 2u);
  uint32_t piece = c->a[3];
  uint16_t piece_count = (uint16_t)c->d[4];
  uint16_t next_count = (uint16_t)(piece_count + 1u);

  uint16_t size = rd16(text_piece_size_table + (uint32_t)(int32_t)(int16_t)size_offset);
  wr16(piece, size);

  c->d[7] = (c->d[7] & 0xFFFF0000u) | size_offset;
  c->a[3] = piece + PIECE_ENTRY_BYTES;
  c->d[4] = (c->d[4] & 0xFFFF0000u) | next_count;
  m68k_flags_add16(c, 1, piece_count, next_count);

  CHARGE(28 + 28 + 154 + 84 + 28 + 112);
  m68k_rts(c);
}
