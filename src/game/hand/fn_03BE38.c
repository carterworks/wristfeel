#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define VISIBLE_LEFT 0x80
#define VISIBLE_RIGHT 0x1C0

static void return_through_object_free(struct cpu *c)
{
  wr32(c->a[7], object_free_clearing_player_action_state_addr);
  m68k_flags_move32(c, object_free_clearing_player_action_state_addr);
}

void hand_03BE38(struct cpu *c)
{
  SYNC(0x03BE38);

  int16_t screen_x = (int16_t)object_slot_screen_x_read(c->a[0]);

  if (screen_x <= VISIBLE_LEFT) {
    return_through_object_free(c);
    CHARGE(112 + 70 + 140 + 112);
  } else if (screen_x >= VISIBLE_RIGHT) {
    return_through_object_free(c);
    CHARGE(112 + 56 + 112 + 70 + 140 + 112);
  } else {
    m68k_flags_cmp16(c, VISIBLE_RIGHT, (uint16_t)screen_x, (uint16_t)(screen_x - VISIBLE_RIGHT));
    CHARGE(112 + 56 + 112 + 56 + 112);
  }
  m68k_rts(c);
}
