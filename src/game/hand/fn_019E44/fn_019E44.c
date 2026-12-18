#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_019E44(struct cpu *c)
{
  SYNC(0x019E44);

  uint16_t y = level_object_y_read(c->a[0]);
  uint16_t limit = (uint16_t)rd16(gameplay_shared_value);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
  m68k_flags_cmp16(c, limit, y, (uint16_t)(y - limit));

  /* The bls lands on the rts either way; only its timing depends on the comparison. */
  int y_at_most_limit = y <= limit;
  CHARGE(84 + 84 + (y_at_most_limit ? 70 : 84) + 112);
  m68k_rts(c);
}
