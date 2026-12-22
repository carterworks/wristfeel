#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define HELD_BIT4 0x10u
#define RELEASED_SUBSTATE 0x0C
#define RELEASED_MARK 1

void hand_01ADAC(struct cpu *c)
{
  SYNC(0x01ADAC);

  uint8_t held = rd8(pad1_state);
  c->d[0] = (c->d[0] & 0xFFFFFF00u) | held;

  if ((held & HELD_BIT4) != 0) {
    m68k_flags_move8(c, held);
    c->z = 0;
    CHARGE(84 + 70 + 56 + 112);
    m68k_rts(c);
    return;
  }

  uint32_t player = c->a[0];
  player_object_layout_substate_write(player, RELEASED_SUBSTATE);
  player_object_layout_terrain_write(player, RELEASED_MARK);
  m68k_flags_move8(c, RELEASED_MARK);

  CHARGE(84 + 70 + 70 + 112 + 112 + 112);
  m68k_rts(c);
}
