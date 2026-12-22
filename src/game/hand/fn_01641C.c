#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LATCH_BIT 0x01
#define HURT_STATE 0x14
#define HURT_TERRAIN 3
#define HURT_RESPONSE_BIT 0x04

void hand_01641C(struct cpu *c)
{
  SYNC(0x01641C);

  uint8_t latch = player_death_latch_read();
  player_death_latch_write(latch | LATCH_BIT);
  if (latch & LATCH_BIT) {
    c->z = 0;
    CHARGE(70 + 168 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint32_t player = c->a[0];
  uint8_t health = rd8(player + player_object_layout_health);
  uint8_t remaining = (uint8_t)(health - 1);
  wr8(player + player_object_layout_health, remaining);
  m68k_flags_sub8(c, 1, health, remaining);
  wr8(player + player_object_layout_state, HURT_STATE);
  wr8(player + player_object_layout_terrain, HURT_TERRAIN);
  m68k_flags_move8(c, HURT_TERRAIN);
  uint8_t response = rd8(player + player_object_layout_terrain_response_bits);
  wr8(player + player_object_layout_terrain_response_bits, response | HURT_RESPONSE_BIT);
  c->z = (response & HURT_RESPONSE_BIT) == 0;

  CHARGE(70 + 168 + 56 + 112 + 112 + 112 + 140 + 112);
  m68k_rts(c);
}
