#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_013F80(struct cpu *c)
{
  SYNC(0x013F80);

  uint8_t level = rd8(level_data_index);
  uint16_t offset_index = (uint16_t)(level * 2);
  int16_t source_offset = (int16_t)rd16(level_tile_attributes_source_table + offset_index);
  c->d[0] = offset_index;
  c->a[0] = level_tile_attributes_source_table + (uint32_t)(int32_t)source_offset;
  c->a[1] = 0xFFFF0000u | tilemap_tile_attributes;
  m68k_flags_add16(c, level, level, offset_index);

  CHARGE(84 + 28 + 84 + 28 + 126 + 56 + 84);
  m68k_jump_to(c, 0x004BBE, 0x013F96);
}
