#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STATE_STEP 4
#define TERRAIN_OFFSET 1
#define STATUS_HIGH_BIT_6 0x40
#define STATUS_HIGH_BIT_2 0x04
#define BOTH_SIZES 0x08080808u
#define MAPPING 1
#define START_RIGHT 0x18u
#define START_DOWN 0x10u

void hand_050CC2(struct cpu *c)
{
  SYNC(0x050CC2);
  uint32_t object = c->a[0];
  uint8_t state = rd8(object + object_slot_state);
  uint8_t next_state = (uint8_t)(state + STATE_STEP);
  wr8(object + object_slot_state, next_state);
  wr8(object + object_slot_terrain_offset, TERRAIN_OFFSET);
  uint8_t status = rd8(object + object_slot_status);
  wr8(object + object_slot_status, (uint8_t)(status | STATUS_HIGH_BIT_6));
  status = rd8(object + object_slot_status);
  wr8(object + object_slot_status, (uint8_t)(status | STATUS_HIGH_BIT_2));
  wr32(object + object_slot_velocity_x, 0);
  wr32(object + object_slot_size_a, BOTH_SIZES);
  wr8(object + object_slot_mapping, MAPPING);
  /* X comes from the addq; the moves and the bsets after it leave X alone. */
  c->x = (uint8_t)(((uint32_t)state + STATE_STEP) >> 8);
  m68k_flags_move8(c, MAPPING);
  CHARGE(70 + 112 + 112 + 140 + 140 + 168 + 168 + 112);
  SYNC(0x050D98);

  uint16_t x = rd16(object + object_slot_position_x);
  uint16_t y = rd16(object + object_slot_position_y);
  wr16(object + routine_3d8_object_home_x, x);
  wr16(object + routine_3d8_object_home_y, y);
  uint16_t start_x = (uint16_t)(x + START_RIGHT);
  uint16_t start_y = (uint16_t)(y + START_DOWN);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | start_x;
  c->d[2] = (c->d[2] & 0xFFFF0000u) | start_y;
  wr16(object + object_slot_position_x, start_x);
  wr16(object + object_slot_position_y, start_y);
  wr16(object + routine_3d8_object_slide_offset, 0);
  wr8(object + object_slot_frame, 0);
  m68k_flags_move8(c, 0);
  /* addi.w #0x10,d2 is the last instruction that sets X */
  c->x = (uint8_t)(((uint32_t)y + START_DOWN) >> 16);
  CHARGE(84 + 84 + 84 + 84 + 56 + 56 + 84 + 84 + 112 + 112 + 112);
  m68k_rts(c);
}
