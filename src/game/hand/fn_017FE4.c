#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FIRST_ANIMATION_ID 0x73
#define LOOKUP_ENABLE_BIT 0x01

void hand_017FE4(struct cpu *c)
{
  SYNC(0x017FE4);

  uint32_t player = c->a[0];
  wr8(player + player_object_layout_anim_lookup_byte, 0);
  uint8_t level_flag = rd8(player + player_object_layout_level_flag);
  if ((level_flag & LOOKUP_ENABLE_BIT) == 0) {
    m68k_flags_move8(c, 0);
    CHARGE(112 + 112 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t animation_id = player_object_layout_animation_id_read(player);
  uint16_t entry = (uint16_t)(animation_id - FIRST_ANIMATION_ID);
  m68k_flags_sub16(c, FIRST_ANIMATION_ID, animation_id, entry);
  uint8_t lookup = rd8(player_anim_from_73_byte_table + (uint32_t)(int16_t)entry);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | (uint32_t)(entry & 0xFF00u) | lookup;
  wr8(player + player_object_layout_anim_lookup_byte, lookup);
  m68k_flags_move8(c, lookup);

  CHARGE(112 + 112 + 56 + 84 + 56 + 98 + 84 + 112);
  m68k_rts(c);
}
