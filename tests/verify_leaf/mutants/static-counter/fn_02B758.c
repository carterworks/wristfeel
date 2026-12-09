#include "m68k.h"
#include "m68k_hand.h"

#define ACTOR_CURRENT_X 0x20
#define ACTOR_CURRENT_Y 0x24
#define ACTOR_PREVIOUS_X 0x1C
#define ACTOR_PREVIOUS_Y 0x1E

static int hand_calls;

void hand_02B758(struct cpu *c)
{
  SYNC(0x02B758);

  hand_calls++;

  uint32_t current_x = rd16(c->a[0] + ACTOR_CURRENT_X);
  wr16(c->a[0] + ACTOR_PREVIOUS_X, current_x);
  m68k_flags_move16(c, current_x);
  CHARGE(84 + 84);

  uint32_t current_y = rd16(c->a[0] + ACTOR_CURRENT_Y);
  wr16(c->a[0] + ACTOR_PREVIOUS_Y, current_y);
  m68k_flags_move16(c, current_y);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | current_y;
  CHARGE(84 + 84 + 112);

  m68k_rts(c);
}
