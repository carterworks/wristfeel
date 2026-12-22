#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define START_ANGLE 0x6000

void hand_041528(struct cpu *c)
{
  SYNC(0x041528);

  uint16_t radius = (uint16_t)c->d[3];
  uint16_t centre_y = (uint16_t)c->d[6];
  uint16_t moved = (uint16_t)(centre_y + radius);
  c->d[6] = (c->d[6] & 0xFFFF0000u) | moved;
  orbit_object_layout_angle_write(c->a[0], START_ANGLE);

  /* X keeps the carry of the centre update: the angle store leaves X alone. */
  c->x = (uint8_t)(moved < centre_y);
  m68k_flags_move16(c, START_ANGLE);

  CHARGE(70 + 28 + 112 + 112);
  m68k_rts(c);
}
