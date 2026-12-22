#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SPRITE_LOW_PRIORITY_BIT 0x10
#define SCENE_WITH_AREAS 4
#define START_OPTION_HIGH_PRIORITY 0x01
#define START_OPTION_SET_LEVEL_FLAGS 0x02
#define LEVEL_FLAG_START_BITS 0x03

void hand_01ED3C(struct cpu *c)
{
  SYNC(0x01ED3C);

  uint32_t player = c->a[0];
  object_slot_flags_write(player,
                          (uint8_t)(object_slot_flags_read(player) | SPRITE_LOW_PRIORITY_BIT));
  uint8_t scene = scene_id_read();
  CHARGE(84 + 140 + 28 + 84 + 56);
  uint16_t table_index;
  if (scene == SCENE_WITH_AREAS) {
    table_index = player_area_index_read();
    c->a[1] = player_start_options_by_area_table;
    CHARGE(56 + 84 + 84);
  } else {
    table_index = scene;
    c->a[1] = player_start_options_by_scene_table;
    CHARGE(70);
  }
  uint8_t options = rd8(c->a[1] + (uint32_t)(int32_t)(int16_t)table_index);
  c->d[0] = (uint32_t)(table_index & 0xFF00u) | options;
  m68k_flags_move8(c, options);
  CHARGE(98 + 70);
  if (options & START_OPTION_HIGH_PRIORITY) {
    uint8_t old_flags = object_slot_flags_read(player);
    object_slot_flags_write(player, (uint8_t)(old_flags & ~SPRITE_LOW_PRIORITY_BIT));
    c->z = (uint8_t)((old_flags & SPRITE_LOW_PRIORITY_BIT) == 0);
    CHARGE(56 + 140);
  } else {
    c->z = 1;
    CHARGE(70);
  }

  SYNC(0x01ED6E);

  if (!(options & START_OPTION_SET_LEVEL_FLAGS)) {
    c->z = 1;
    CHARGE(70 + 70 + 112);
    m68k_rts(c);
    return;
  }
  uint8_t level_flag = player_object_layout_level_flag_read(player);
  player_object_layout_level_flag_write(player, (uint8_t)(level_flag | LEVEL_FLAG_START_BITS));
  player_object_layout_substate_write(player, 0);
  player_object_layout_aim_angle_write(player, 0);
  object_angle_target_write(0);
  m68k_flags_move8(c, 0);
  CHARGE(70 + 56 + 140 + 140 + 112 + 112 + 140 + 112);
  m68k_rts(c);
}
