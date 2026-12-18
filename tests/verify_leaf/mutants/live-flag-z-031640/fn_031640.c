#include "m68k.h"
#include "m68k_hand.h"

#define TARGET_RECORD 0x3A
#define OBJECT_X 0x20
#define OBJECT_Y 0x24
#define WORD_MASK 0xFFFFu
#define MATCH_DISTANCE 0x20

void hand_031640(struct cpu *c)
{
  SYNC(0x031640);

  uint32_t target = rd16(c->a[0] + TARGET_RECORD);
  c->a[1] = (uint32_t)(int32_t)(int16_t)target;
  CHARGE(84);

  uint32_t x = rd16(c->a[0] + OBJECT_X);
  c->d[0] = (c->d[0] & ~WORD_MASK) | x;
  m68k_flags_logic16(c, x);
  CHARGE(84);

  uint32_t target_x = rd16(c->a[1] + OBJECT_X);
  uint32_t difference_x = (x - target_x) & WORD_MASK;
  m68k_flags_sub16(c, target_x, x, difference_x);
  c->d[0] = (c->d[0] & ~WORD_MASK) | difference_x;
  CHARGE(84);

  if (c->n ^ c->v) {
    uint32_t magnitude = (0u - difference_x) & WORD_MASK;
    m68k_flags_sub16(c, difference_x, 0, magnitude);
    difference_x = magnitude;
    c->d[0] = (c->d[0] & ~WORD_MASK) | difference_x;
    CHARGE(70 - 14 + 28);
  } else {
    CHARGE(70);
  }

  uint32_t beyond_x = (difference_x - MATCH_DISTANCE) & WORD_MASK;
  m68k_flags_cmp16(c, MATCH_DISTANCE, difference_x, beyond_x);
  CHARGE(56);

  if (!c->z && !(c->n ^ c->v)) {
    c->d[0] &= ~WORD_MASK;
    m68k_flags_move16(c, 0);
    CHARGE(70 + 56 + 112);
    c->z ^= 1;
    m68k_rts(c);
    return;
  }
  CHARGE(70 - 14);

  uint32_t y = rd16(c->a[0] + OBJECT_Y);
  c->d[0] = (c->d[0] & ~WORD_MASK) | y;
  m68k_flags_logic16(c, y);
  CHARGE(84);

  uint32_t target_y = rd16(c->a[1] + OBJECT_Y);
  uint32_t difference_y = (y - target_y) & WORD_MASK;
  m68k_flags_sub16(c, target_y, y, difference_y);
  c->d[0] = (c->d[0] & ~WORD_MASK) | difference_y;
  CHARGE(84);

  if (c->n ^ c->v) {
    uint32_t magnitude = (0u - difference_y) & WORD_MASK;
    m68k_flags_sub16(c, difference_y, 0, magnitude);
    difference_y = magnitude;
    c->d[0] = (c->d[0] & ~WORD_MASK) | difference_y;
    CHARGE(70 - 14 + 28);
  } else {
    CHARGE(70);
  }

  uint32_t beyond_y = (difference_y - MATCH_DISTANCE) & WORD_MASK;
  m68k_flags_cmp16(c, MATCH_DISTANCE, difference_y, beyond_y);
  CHARGE(56);

  if (!c->z && !(c->n ^ c->v)) {
    c->d[0] &= ~WORD_MASK;
    m68k_flags_move16(c, 0);
    CHARGE(70 + 56 + 112);
    c->z ^= 1;
    m68k_rts(c);
    return;
  }
  CHARGE(70 - 14);

  c->d[0] = (c->d[0] & ~WORD_MASK) | 1u;
  m68k_flags_move16(c, 1);
  CHARGE(56 + 112);
  c->z ^= 1;
  m68k_rts(c);
}
