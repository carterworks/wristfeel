#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SEGMENT_OFFSET_MASK 0x3Fu
#define ODD_SEGMENT_BIT 0x40u
#define SEGMENT_SIZE 0x40u
#define SEGMENT_SHIFT 6
#define SEGMENT_INDEX_MASK 7u

void hand_05453C(struct cpu *c)
{
  SYNC(0x05453C);

  uint16_t angle = (uint16_t)c->d[0];
  uint16_t offset = (uint16_t)(angle & SEGMENT_OFFSET_MASK);
  CHARGE(28 + 56 + 70);

  if ((angle & ODD_SEGMENT_BIT) != 0) {
    uint16_t negated = (uint16_t)-offset;
    uint8_t low = (uint8_t)negated;
    uint8_t mirrored_low = (uint8_t)(low + SEGMENT_SIZE);
    offset = (uint16_t)((negated & 0xFF00u) | mirrored_low);
    /* X keeps the carry of the byte add: the moves and masks after it leave X alone. */
    c->x = (uint8_t)(mirrored_low < low);
    CHARGE(56 + 28 + 56);
  } else {
    CHARGE(70);
  }

  uint16_t segment = (uint16_t)((angle >> SEGMENT_SHIFT) & SEGMENT_INDEX_MASK);
  uint8_t code = rd8(angle_segment_code_table + segment);

  c->d[1] = (c->d[1] & 0xFFFF0000u) | offset;
  c->d[2] = (c->d[2] & 0xFFFF0000u) | code;
  c->a[3] = angle_segment_code_table;
  m68k_flags_move8(c, code);

  CHARGE(28 + (42 + 84) + 56 + 56 + 98 + 112);
  m68k_rts(c);
}
