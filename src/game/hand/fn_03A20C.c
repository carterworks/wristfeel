#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PULL_SHIFT 8
#define BRAKE_SHIFT 2

void hand_03A20C(struct cpu *c)
{
  SYNC(0x03A20C);

  uint16_t target = (uint16_t)c->d[4];
  uint16_t position = (uint16_t)c->d[2];
  uint16_t velocity = (uint16_t)c->d[3];
  uint16_t gap = (uint16_t)(target - position);

  if (gap == 0) {
    c->d[6] = 0;
    m68k_flags_sub16(c, position, target, gap);
    CHARGE(28 + 28 + 28 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t step = (uint16_t)-(int16_t)((int16_t)gap >> PULL_SHIFT);
  CHARGE(28 + 28 + 28 + 56 + (42 + 112) + 28 + 28 + 28);
  uint16_t sign_test = (uint16_t)(step ^ velocity);
  int same_direction = (sign_test & 0x8000u) == 0;
  if (same_direction) {
    CHARGE(70);
  } else {
    step = (uint16_t)(step << BRAKE_SHIFT);
    CHARGE(56 + (42 + 28));
  }
  uint16_t moved = (uint16_t)(velocity + step);

  c->d[6] = step;
  c->d[0] = (c->d[0] & 0xFFFF0000u) | sign_test;
  c->d[3] = (c->d[3] & 0xFFFF0000u) | moved;
  m68k_flags_add16(c, step, velocity, moved);

  CHARGE(28 + 112);
  m68k_rts(c);
}
