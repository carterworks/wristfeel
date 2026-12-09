#include "m68k.h"
#include "m68k_hand.h"

#define OBJECT_VELOCITY_X 0x1C
#define FAST_SPEED 0x200
#define SLOW_DECAY 8
#define FAST_DECAY 0x28

static uint32_t with_low_word(uint32_t reg, uint32_t value)
{
  return (reg & 0xFFFF0000u) | (value & 0xFFFFu);
}

void hand_01A7D2(struct cpu *c)
{
  SYNC(0x01A7D2);

  uint32_t field = c->a[0] + OBJECT_VELOCITY_X;
  uint16_t velocity = rd16(field);
  c->d[0] = with_low_word(c->d[0], velocity);
  if (velocity == 0) {
    m68k_flags_move16(c, 0);
    CHARGE(84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  int moving_left = (velocity & 0x8000) != 0;
  uint16_t speed = moving_left ? (uint16_t)-velocity : velocity;
  int fast = speed > FAST_SPEED;
  uint16_t decay = fast ? FAST_DECAY : SLOW_DECAY;
  c->d[0] = with_low_word(c->d[0], speed);
  c->d[1] = decay;

  uint16_t decayed = moving_left ? velocity + decay : velocity - decay;
  if (moving_left)
    m68k_flags_add16(c, decay, velocity, decayed);
  else
    m68k_flags_sub16(c, decay, velocity, decayed);

  int overshot = moving_left ? (decayed & 0x8000) == 0 : velocity <= decay;
  if (overshot) {
    decayed = 0;
    m68k_flags_move16(c, 0);
  }
  wr16(field, decayed);

  /* Cost of the original's path: test, sign fix-up, step choice, re-test, step, exit. */
  int clocks = 84 + 56 + 28 + 56 + 84 + 112;
  clocks += moving_left ? 56 + 28 : 70;
  clocks += fast ? 56 + 28 : 70;
  clocks += moving_left ? 70 : 56;
  if (!overshot)
    clocks += 70 + 112;
  else
    clocks += moving_left ? 56 + 112 + 112 : 56 + 70 + 112 + 112;
  CHARGE(clocks);
  m68k_rts(c);
}
