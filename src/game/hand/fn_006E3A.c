#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define MAP_COLUMN_SHIFT 8
#define MAP_ROW_SHIFT 2
#define MAP_ROW_MASK 0xFFC0
#define CELL_COLUMN_SHIFT 3
#define CELL_COLUMN_MASK 0x001E
#define CELL_ROW_MASK 0x01E0
#define BLOCK_ROTATE 7
#define NO_BLOCK 0xFFFFFFFFu

static uint32_t with_low_word(uint32_t reg, uint32_t value)
{
  return (reg & 0xFFFF0000u) | (value & 0xFFFFu);
}

void hand_006E3A(struct cpu *c)
{
  SYNC(0x006E3A);

  uint16_t x = (uint16_t)c->d[1];
  uint16_t y = (uint16_t)c->d[2];
  uint16_t map_column = (uint16_t)(x >> MAP_COLUMN_SHIFT);
  uint16_t map_row = (uint16_t)((y >> MAP_ROW_SHIFT) & MAP_ROW_MASK);
  uint16_t map_offset = (uint16_t)(map_row + map_column);
  c->d[3] = with_low_word(c->d[3], map_column);
  c->d[4] = with_low_word(c->d[4], map_offset);
  m68k_flags_add16(c, map_column, map_row, map_offset);
  uint8_t block = rd8(c->a[1] + (uint32_t)(int32_t)(int16_t)map_offset);
  c->d[0] = block;
  m68k_flags_move8(c, block);
  CHARGE(28 + 28 + 154 + 70 + 56 + 28 + 28 + 98);
  if (block == 0 || (block & 0x80u) != 0) {
    /* lea of an absolute short address sign-extends it, so a1 carries the high byte. */
    c->a[1] = (uint32_t)(int32_t)(int16_t)empty_level_block;
    c->d[0] = NO_BLOCK;
    m68k_flags_move32(c, NO_BLOCK);
    if (block == 0) {
      CHARGE(70);
    } else {
      CHARGE(56 + 70);
    }
    CHARGE(56 + 28 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(56 + 56);

  SYNC(0x006E52);
  uint16_t index = (uint16_t)(block - 1);
  uint16_t block_offset = (uint16_t)((index >> BLOCK_ROTATE) | (index << (16 - BLOCK_ROTATE)));
  uint16_t cell_column = (uint16_t)((x >> CELL_COLUMN_SHIFT) & CELL_COLUMN_MASK);
  uint16_t cell_row = (uint16_t)((uint16_t)(y + y) & CELL_ROW_MASK);
  uint16_t partial = (uint16_t)(block_offset + cell_column);
  uint16_t offset = (uint16_t)(partial + cell_row);
  c->d[3] = with_low_word(c->d[3], cell_column);
  c->d[4] = with_low_word(c->d[4], cell_row);
  m68k_flags_add16(c, cell_row, partial, offset);
  CHARGE(28 + 140 + 28 + 28 + 84 + 56 + 28 + 28 + 56 + 28 + 84 + 28);
  uint32_t base = level_block_tiles;
  if ((c->d[5] & 0xFFFFu) != 0) {
    base = plane_b_tile_indices_read();
    CHARGE(56 + 112);
  } else {
    CHARGE(70);
  }
  c->a[1] = base + (uint32_t)(int32_t)(int16_t)offset;
  c->d[0] = 0;
  m68k_flags_move32(c, 0);
  CHARGE(84 + 28 + 112);
  m68k_rts(c);
}
