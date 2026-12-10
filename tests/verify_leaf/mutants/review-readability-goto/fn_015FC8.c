#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STEP 6
#define FACING_BIT 0x01

static void negate_step(struct cpu *c)
{
  uint32_t negated = (0u - STEP) & 0xFFu;
  c->d[0] = negated;
  m68k_flags_sub8(c, STEP, 0, negated);
}

void hand_015FC8(struct cpu *c)
{
  SYNC(0x015FC8);

  c->d[0] = STEP;
  uint32_t velocity = rd16(c->a[0] + object_slot_velocity_x);
  m68k_flags_logic16(c, velocity);

  if (velocity & 0x8000u) {
    CHARGE(28 + 84 + 56 + 70 + 112);
    m68k_rts(c);
    return;
  }
  if (velocity == 0)
    goto standing;
  negate_step(c);
  CHARGE(28 + 84 + 56 + 56 + 28 + 112);
  m68k_rts(c);
  return;

standing:;

  uint32_t facing = rd8(c->a[0] + object_slot_facing);
  if (facing & FACING_BIT) {
    c->z = 0;
    CHARGE(28 + 84 + 70 + 112 + 70 + 112);
    m68k_rts(c);
    return;
  }
  negate_step(c);
  CHARGE(28 + 84 + 70 + 112 + 56 + 28 + 112);
  m68k_rts(c);
}
