#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define DEPTH_BAND_SHIFT 5
#define PALETTE_INDEX_MASK 3u
#define PALETTE_BYTES_SHIFT 7
#define PALETTE_LONGS 32

void hand_011A9C(struct cpu *c)
{
  SYNC(0x011A9C);

  uint16_t player_y = (uint16_t)player_object_layout_y_read(player_object);
  uint16_t surface_y = (uint16_t)rd16(gameplay_shared_value);
  uint16_t depth = (uint16_t)(player_y - surface_y);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | depth;
  m68k_flags_sub16(c, surface_y, player_y, depth);
  if ((int16_t)depth < 0) {
    CHARGE(84 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t band = (uint16_t)(depth >> DEPTH_BAND_SHIFT);
  c->x = (uint8_t)((depth >> (DEPTH_BAND_SHIFT - 1)) & 1);
  uint8_t table_byte = rd8(scene_3_depth_palette_table + band);
  uint16_t index = (uint16_t)(table_byte & PALETTE_INDEX_MASK);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | index;
  uint8_t current = scene_3_depth_palette_read();
  m68k_flags_cmp8(c, current, index, (uint8_t)(index - current));
  CHARGE(84 + 84 + 56 + (42 + 70) + 98 + 56 + 84);
  if (index == current) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(56);
  SYNC(0x011AB6);

  scene_3_depth_palette_write((uint8_t)index);
  uint16_t palette_offset = (uint16_t)(index << PALETTE_BYTES_SHIFT);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | palette_offset;
  c->x = 0;
  c->a[0] = scene_3_depth_palettes + palette_offset;
  c->a[1] = (uint32_t)(int32_t)(int16_t)hint_palette_buffer;
  c->d[5] = (c->d[5] & 0xFFFF0000u) | (PALETTE_LONGS - 1);
  m68k_flags_move16(c, PALETTE_LONGS - 1);
  CHARGE(84 + (42 + 98) + 84 + 56 + 56 + 56);

  for (;;) {
    SYNC(0x011ACC);
    uint32_t colours = rd32(c->a[0]);
    c->a[0] += 4;
    wr32(c->a[1], colours);
    c->a[1] += 4;
    m68k_flags_move32(c, colours);
    uint16_t remaining = (uint16_t)(c->d[5] - 1);
    c->d[5] = (c->d[5] & 0xFFFF0000u) | remaining;
    if (remaining == 0xFFFFu) {
      CHARGE(140 + 98 + 112);
      break;
    }
    CHARGE(140 + 70);
  }
  m68k_rts(c);
}
