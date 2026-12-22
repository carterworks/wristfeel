#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define RIGHT_EDGE_X 0x1E48
#define LEFT_EDGE_X 0x1DE0

static void stop_at_edge(struct cpu *c, uint32_t object, uint16_t edge)
{
  c->d[0] = (c->d[0] & 0xFFFF0000u) | edge;
  wr16(object + object_slot_position_x, edge);
  object_slot_velocity_x_write(object, 0);
  m68k_flags_move16(c, 0);
}

void hand_022580(struct cpu *c)
{
  SYNC(0x022580);

  uint32_t object = c->a[0];
  uint16_t x = rd16(object + object_slot_position_x);

  if ((int16_t)x > RIGHT_EDGE_X) {
    stop_at_edge(c, object, RIGHT_EDGE_X);
    CHARGE(56 + 84 + 70 + 84 + 112 + 112);
    m68k_rts(c);
    return;
  }

  if ((int16_t)x < LEFT_EDGE_X) {
    stop_at_edge(c, object, LEFT_EDGE_X);
    CHARGE(56 + 84 + 56 + 56 + 84 + 70 + 84 + 112 + 112);
    m68k_rts(c);
    return;
  }

  c->d[0] = (c->d[0] & 0xFFFF0000u) | LEFT_EDGE_X;
  m68k_flags_cmp16(c, x, LEFT_EDGE_X, (uint16_t)(LEFT_EDGE_X - x));
  CHARGE(56 + 84 + 56 + 56 + 84 + 56 + 112);
  m68k_rts(c);
}
