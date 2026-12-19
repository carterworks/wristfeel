#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define HALF_SECTOR 8

void hand_01618E(struct cpu *c)
{
  SYNC(0x01618E);

  uint32_t player = c->a[0];
  uint8_t rounded_angle = (uint8_t)(player_object_layout_move_angle_read(player) + HALF_SECTOR);
  uint16_t sector = (uint16_t)(rounded_angle >> 4);
  uint16_t offset_index = (uint16_t)(sector * 2);
  uint16_t animation = rd16(player_angle_animation_table + offset_index);
  c->d[0] = offset_index;
  player_object_layout_animation_id_write(player, animation);
  /* X stays from the add.w that doubled the sector; the move.w sets the rest. */
  m68k_flags_add16(c, sector, sector, offset_index);
  m68k_flags_move16(c, animation);

  CHARGE(28 + 84 + 28 + 42 + 56 + 28 + 154 + 84);
  m68k_jump_to(c, 0x0158A2, 0x0161A0);
}
