#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define MINIMUM_COORDINATE 0x10

static unsigned raise_to_minimum(struct cpu *c, uint16_t coordinate)
{
  c->d[0] = (c->d[0] & 0xFFFF0000u) | coordinate;
  if ((int16_t)coordinate > MINIMUM_COORDINATE) {
    m68k_flags_cmp16(c, MINIMUM_COORDINATE, coordinate,
                     (uint16_t)(coordinate - MINIMUM_COORDINATE));
    return 0;
  }
  m68k_flags_move16(c, MINIMUM_COORDINATE);
  return 1;
}

void hand_049F2C(struct cpu *c)
{
  SYNC(0x049F2C);

  uint32_t object = c->a[0];
  int clocks = 0;
  clocks += 84 + 56 + 84 + 56 + 112;
  if (raise_to_minimum(c, level_object_x_read(object))) {
    level_object_x_write(object, MINIMUM_COORDINATE);
    clocks += 56 + 112;
  } else {
    clocks += 70;
  }
  if (raise_to_minimum(c, level_object_y_read(object))) {
    level_object_y_write(object, MINIMUM_COORDINATE);
    clocks += 56 + 112;
  } else {
    clocks += 70;
  }
  CHARGE(clocks);
  m68k_rts(c);
}
