#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define MOVE_STEP_FIXED 0x120000u
#define BOTTOM_Y 0x2B0
#define CAMERA_Y_EFFECT_BIT 0x08
#define CAMERA_Y_EFFECT 8
#define NEXT_MOVING_STATE 0x20
#define WAIT_FRAMES 0xB4

void hand_01162E(struct cpu *c)
{
  SYNC(0x01162E);

  uint32_t moving_y = scene_3_moving_y_fixed_read();
  uint32_t moved_y = moving_y + MOVE_STEP_FIXED;
  scene_3_moving_y_fixed_write(moved_y);
  m68k_flags_add32(c, MOVE_STEP_FIXED, moving_y, moved_y);
  uint16_t y = (uint16_t)(moved_y >> 16);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
  scene_3_moving_y_write(y);
  m68k_flags_cmp16(c, BOTTOM_Y, y, (uint16_t)(y - BOTTOM_Y));
  if ((int16_t)y < BOTTOM_Y) {
    CHARGE(70 + 224 + 84 + 84 + 56 + 70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(70 + 224 + 84 + 84 + 56 + 56);

  SYNC(0x0117CC);
  scene_flags_write((uint8_t)(scene_flags_read() | CAMERA_Y_EFFECT_BIT));
  camera_y_effect_word_write(CAMERA_Y_EFFECT);
  scene_3_moving_state_write(NEXT_MOVING_STATE);
  wr16(scene_3_moving_y_fixed, WAIT_FRAMES);
  m68k_flags_move16(c, WAIT_FRAMES);
  CHARGE(140 + 112 + 112 + 112 + 112);
  m68k_rts(c);
}
