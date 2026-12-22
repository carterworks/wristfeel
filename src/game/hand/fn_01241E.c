#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STATE_MASK 0x7Fu
#define STATE_DYING 0x14
#define KILL_MARGIN 0x14
#define DEATH_LATCH_BIT 0x01u
#define DYING_ACTION 0x0C
#define DYING_TERRAIN 3

void hand_01241E(struct cpu *c)
{
  SYNC(0x01241E);

  uint16_t state = (uint16_t)(player_object_layout_state_read(player_object) & STATE_MASK);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | state;
  m68k_flags_cmp8(c, STATE_DYING, state, (uint8_t)(state - STATE_DYING));
  if (state == STATE_DYING) {
    CHARGE(84 + 56 + 56 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint32_t player = (uint32_t)(int32_t)(int16_t)player_object;
  c->a[1] = player;
  uint16_t line = (uint16_t)rd16(kill_line_y);
  uint16_t threshold = (uint16_t)(line - KILL_MARGIN);
  c->x = line < KILL_MARGIN;
  c->d[0] = (c->d[0] & 0xFFFF0000u) | threshold;
  uint16_t player_y = (uint16_t)player_object_layout_y_read(player);
  m68k_flags_cmp16(c, player_y, threshold, (uint16_t)(threshold - player_y));
  int clocks = 0;
  clocks += 84 + 56 + 56 + 56 + 56 + 84 + 56 + 84;
  if ((int16_t)threshold > (int16_t)player_y) {
    clocks += 70 + 112;
    CHARGE(clocks);
    m68k_rts(c);
    return;
  }
  clocks += 56;
  CHARGE(clocks);
  SYNC(0x01243E);

  uint8_t latch = player_death_latch_read();
  c->z = (uint8_t)((latch & DEATH_LATCH_BIT) == 0);
  player_death_latch_write((uint8_t)(latch | DEATH_LATCH_BIT));
  if ((latch & DEATH_LATCH_BIT) != 0) {
    CHARGE(168 + 70 + 112);
    m68k_rts(c);
    return;
  }

  player_object_layout_state_write(player, STATE_DYING);
  object_next_action_write(DYING_ACTION);
  uint8_t health = player_object_layout_health_read(player);
  uint8_t new_health = (uint8_t)(health - 1);
  player_object_layout_health_write(player, new_health);
  m68k_flags_sub8(c, 1, health, new_health);
  player_object_layout_terrain_write(player, DYING_TERRAIN);
  hud_write_only_flag_write(1);
  m68k_flags_move8(c, 1);
  CHARGE(168 + 56 + 112 + 140 + 112 + 112 + 112 + 112);
  m68k_rts(c);
}
