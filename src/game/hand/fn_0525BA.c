#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0525BA(struct cpu *c)
{
  SYNC(0x0525BA);

  uint16_t y = level_object_y_read(c->a[0]);
  wr16(camera_y, y);
  c->d[2] = (c->d[2] & 0xFFFF0000u) | y;
  m68k_flags_move16(c, y);

  CHARGE(84 + 84 + 112);
  m68k_rts(c);
}
