#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FALL_STEP 0x28000
#define TOP_Y 0x100
#define NEXT_STATE 0x0C
#define TOP_VIEW_ROW_SPEED_MASK 7
#define SCENE_FLAG_BIT_3 0x08
#define SCENE_FLAG_BIT_4 0x10

void hand_011876(struct cpu *c)
{
  SYNC(0x011876);

  pad_override_flag_write(1);
  wr16(player_object + object_slot_velocity_x, 0);
  uint32_t moving_y_fixed = scene_3_moving_y_fixed_read();
  uint32_t raised = moving_y_fixed - FALL_STEP;
  scene_3_moving_y_fixed_write(raised);
  /* X is the borrow of subi.l; nothing after it in this function changes X. */
  c->x = moving_y_fixed < FALL_STEP;

  uint16_t y = rd16(scene_3_moving_y_fixed);
  m68k_flags_cmp16(c, TOP_Y, y, (uint16_t)(y - TOP_Y));
  if ((int16_t)y > TOP_Y) {
    CHARGE(70 + 112 + 112 + 224 + 84 + 56 + 70);
  } else {
    c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
    CHARGE(70 + 112 + 112 + 224 + 84 + 56 + 56);

    SYNC(0x011936);
    y = TOP_Y;
    scene_3_state_write(NEXT_STATE);
    view_row_speed_mask_write(TOP_VIEW_ROW_SPEED_MASK);
    scene_flags_write(scene_flags_read() & (uint8_t)~SCENE_FLAG_BIT_3);
    scene_flags_write(scene_flags_read() & (uint8_t)~SCENE_FLAG_BIT_4);
    CHARGE(56 + 112 + 112 + 140 + 140);
  }

  c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
  wr16(gameplay_shared_value, y);
  m68k_flags_move16(c, y);
  CHARGE(84 + 112);
  m68k_rts(c);
}
