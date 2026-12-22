#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STATE_NUMBER_MASK 0x7F
#define STATE_SPECIAL_A 0x07
#define STATE_SPECIAL_B 0x1A
#define STATUS_SECOND_TABLE 0x80
#define TERRAIN_ALTERNATE_TABLES 0x01
#define FRAME_TABLE_BYTES 0x20
#define FLIP_TABLE_BYTES 0x10
#define KEEP_LOW_FLAGS 0x3F
#define ANGLE_ROUNDING 8
#define ANGLE_SECTOR_SHIFT 4
#define SECOND_ROW_OFFSET 0x10
#define ALTERNATE_FRAME_ENABLED 0x02
#define ALTERNATE_FRAME_PHASE 0x02
#define ALTERNATE_FRAME_STEP 3

static uint32_t sign_extend_word(uint16_t value)
{
  return (uint32_t)(int32_t)(int16_t)value;
}

void hand_016AF2(struct cpu *c)
{
  SYNC(0x016AF2);
  uint32_t slot = c->a[0];
  uint32_t player = sign_extend_word(level_object_owner_read(slot));
  c->a[1] = player;
  c->a[2] = grid_slot_frame_table;
  c->a[3] = grid_slot_flip_table;
  uint8_t state = (uint8_t)(player_object_layout_state_read(player) & STATE_NUMBER_MASK);
  c->d[1] = state;
  m68k_flags_cmp8(c, STATE_SPECIAL_A, state, (uint8_t)(state - STATE_SPECIAL_A));
  CHARGE(84 + 84 + 84 + 28 + 84 + 56);
  int use_special = 0;
  if (state == STATE_SPECIAL_A) {
    CHARGE(70);
    use_special = 1;
  } else {
    m68k_flags_cmp8(c, STATE_SPECIAL_B, state, (uint8_t)(state - STATE_SPECIAL_B));
    CHARGE(56 + 56);
    if (state == STATE_SPECIAL_B) {
      CHARGE(70);
      use_special = 1;
    } else {
      CHARGE(56 + 70);
    }
  }
  int check_terrain = 1;
  if (use_special) {
    SYNC(0x016B16);
    player = c->a[1];
    c->a[2] = grid_slot_frame_special_tables;
    c->a[3] = grid_slot_flip_special_tables;
    uint8_t status = player_object_layout_status_read(player);
    c->z = (uint8_t)((status & STATUS_SECOND_TABLE) == 0);
    CHARGE(84 + 84 + 112);
    if (status & STATUS_SECOND_TABLE) {
      c->a[2] += FRAME_TABLE_BYTES;
      c->a[3] += FLIP_TABLE_BYTES;
      CHARGE(56 + 84 + 84 + 70);
      check_terrain = 0;
    } else {
      CHARGE(70);
    }
  }
  if (check_terrain) {
    uint8_t terrain_bits = player_object_layout_terrain_response_bits_read(player);
    c->z = (uint8_t)((terrain_bits & TERRAIN_ALTERNATE_TABLES) == 0);
    CHARGE(112);
    if (terrain_bits & TERRAIN_ALTERNATE_TABLES) {
      c->a[2] = grid_slot_frame_terrain_table;
      c->a[3] = grid_slot_flip_terrain_table;
      CHARGE(56 + 84 + 84);
    } else {
      CHARGE(70);
    }
  }
  SYNC(0x016B48);
  slot = c->a[0];
  player = c->a[1];
  uint8_t rounded_angle = (uint8_t)(player_object_layout_move_angle_read(player) + ANGLE_ROUNDING);
  c->x = (uint8_t)((rounded_angle >> (ANGLE_SECTOR_SHIFT - 1)) & 1);
  uint16_t index = (uint16_t)(rounded_angle >> ANGLE_SECTOR_SHIFT);
  uint8_t flip_bits = rd8(c->a[3] + index);
  uint8_t slot_flags = (uint8_t)((object_slot_flags_read(slot) & KEEP_LOW_FLAGS) | flip_bits);
  c->d[1] = slot_flags;
  object_slot_flags_write(slot, slot_flags);
  uint8_t row = level_object_slot_row_read(slot);
  m68k_flags_move8(c, row);
  CHARGE(28 + 84 + 28 + 98 + 28 + 84 + 98 + 84 + 84);
  if (row == 0) {
    CHARGE(70);
  } else {
    uint16_t row_index = (uint16_t)(index + SECOND_ROW_OFFSET);
    m68k_flags_add16(c, SECOND_ROW_OFFSET, index, row_index);
    index = row_index;
    CHARGE(56 + 56);
  }
  c->d[0] = index;
  SYNC(0x016B6A);
  slot = c->a[0];
  player = c->a[1];
  index = (uint16_t)c->d[0];
  uint8_t frame = rd8(c->a[2] + index);
  object_slot_frame_write(slot, frame);
  m68k_flags_move8(c, frame);
  uint8_t terrain_bits = player_object_layout_terrain_response_bits_read(player);
  c->z = (uint8_t)((terrain_bits & TERRAIN_ALTERNATE_TABLES) == 0);
  CHARGE(154 + 112);
  if (terrain_bits & TERRAIN_ALTERNATE_TABLES) {
    CHARGE(56 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(70);
  uint8_t alternate = grid_slot_object_alternate_frame_flags_read(slot);
  c->z = (uint8_t)((alternate & ALTERNATE_FRAME_ENABLED) == 0);
  CHARGE(112);
  if (alternate & ALTERNATE_FRAME_ENABLED) {
    uint8_t frames = grid_slot_object_frame_count_read(slot);
    c->z = (uint8_t)((frames & ALTERNATE_FRAME_PHASE) == 0);
    CHARGE(56 + 112);
    if (frames & ALTERNATE_FRAME_PHASE) {
      uint8_t shown = object_slot_frame_read(slot);
      uint8_t alternate_frame = (uint8_t)(shown + ALTERNATE_FRAME_STEP);
      object_slot_frame_write(slot, alternate_frame);
      m68k_flags_add8(c, ALTERNATE_FRAME_STEP, shown, alternate_frame);
      CHARGE(56 + 112);
    } else {
      CHARGE(70);
    }
  } else {
    CHARGE(70);
  }
  CHARGE(112);
  m68k_rts(c);
}
