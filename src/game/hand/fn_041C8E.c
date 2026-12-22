#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define RESPONSE_BIT_2 0x04
#define HURT_TERRAIN 3
#define LEVEL_FLAG_BIT_0 0x01
#define HURT_STATE 0x14
#define HURT_SUBSTATE 0x0B

void hand_041C8E(struct cpu *c)
{
  SYNC(0x041C8E);

  uint32_t player = c->a[1];
  uint8_t health = player_object_layout_health_read(player);
  uint8_t lowered = (uint8_t)(health - 1);
  player_object_layout_health_write(player, lowered);
  m68k_flags_sub8(c, 1, health, lowered);
  grab_search_active_write(0);
  object_slot_next_write(player, (uint16_t)c->a[0]);
  player_object_layout_terrain_response_bits_write(
      player, (uint8_t)(player_object_layout_terrain_response_bits_read(player) & ~RESPONSE_BIT_2));
  player_object_layout_terrain_write(player, HURT_TERRAIN);

  int charge = 0;
  charge += 112 + 140 + 84 + 140 + 112 + 112;
  if (player_object_layout_level_flag_read(player) & LEVEL_FLAG_BIT_0) {
    player_object_layout_substate_write(player, HURT_SUBSTATE);
    m68k_flags_move8(c, HURT_SUBSTATE);
    charge += 70 + 112 + 112;
  } else {
    player_object_layout_state_write(player, HURT_STATE);
    m68k_flags_move8(c, HURT_STATE);
    charge += 56 + 112 + 112;
  }
  CHARGE(charge);
  m68k_rts(c);
}
