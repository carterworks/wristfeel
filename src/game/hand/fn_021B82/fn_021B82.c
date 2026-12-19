#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STARTED_BIT 0x80
#define HIDDEN_FLAG 0x02
#define TRIGGER_PLAYER_X 0xE0
#define NEXT_STATE 2

void hand_021B82(struct cpu *c)
{
  SYNC(0x021B82);

  uint32_t object = c->a[0];
  uint8_t state = rd8(object + object_slot_state);
  wr8(object + object_slot_state, state | STARTED_BIT);
  CHARGE(70 + 140 + 56 + 84 + 56);
  if (state & STARTED_BIT) {
    CHARGE(70);
  } else {
    wr8(object + object_slot_flags, rd8(object + object_slot_flags) | HIDDEN_FLAG);
    CHARGE(56 + 140);
  }

  c->a[1] = (uint32_t)(int16_t)player_object;
  uint16_t player_x = player_object_layout_x_read(player_object);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | player_x;
  if ((int16_t)player_x < TRIGGER_PLAYER_X) {
    m68k_flags_cmp16(c, TRIGGER_PLAYER_X, player_x, (uint16_t)(player_x - TRIGGER_PLAYER_X));
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }

  wr8(object + object_slot_state, NEXT_STATE);
  m68k_flags_move8(c, NEXT_STATE);
  CHARGE(56 + 112 + 112);
  m68k_rts(c);
}
