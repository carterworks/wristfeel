#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

/* muls.w takes 2 extra cycles for each 01 or 10 bit pair in its source with a 0 appended below bit 0. */
static int muls_clocks(uint16_t source)
{
  int transitions = 0;
  uint32_t pairs = (((uint32_t)source << 1) ^ source) & 0xFFFFu;
  for (; pairs != 0; pairs &= pairs - 1) {
    transitions += 1;
  }
  return 266 + transitions * 2 * 7;
}

static uint32_t square(int16_t value)
{
  return (uint32_t)((int32_t)value * (int32_t)value);
}

void hand_057270(struct cpu *c)
{
  SYNC(0x057270);

  int16_t dx = (int16_t)(c->d[1] - c->d[3]);
  int16_t dy = (int16_t)(c->d[2] - c->d[4]);
  /* X survives from the sub.w of the y coordinates: muls leaves it alone. */
  c->x = (uint8_t)((uint16_t)c->d[2] < (uint16_t)c->d[4]);
  uint32_t dx_squared = square(dx);
  c->d[1] = dx_squared;
  c->d[2] = (c->d[2] & 0xFFFF0000u) | (uint16_t)dy;
  m68k_flags_move32(c, dx_squared);
  int multiply_x = muls_clocks((uint16_t)dx);
  CHARGE(28 + 28 + multiply_x);
  SYNC(0x057276);

  dy = (int16_t)c->d[2];
  uint32_t dy_squared = square(dy);
  uint32_t distance_squared = c->d[1] + dy_squared;
  m68k_flags_add32(c, dy_squared, c->d[1], distance_squared);
  c->d[1] = distance_squared;
  c->d[2] = dy_squared;
  int multiply_y = muls_clocks((uint16_t)dy);
  CHARGE(multiply_y + 56 + 112);
  m68k_rts(c);
}
