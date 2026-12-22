#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define TRIGGER_CONTROL_MODE 4
#define DROP_STATE 0x14
#define DROP_FRAME 9
#define DROP_VELOCITY_Y 0xC0
#define OFFSET_FROM_ANCHOR_X 0x14
#define START_Y 0xFFC0

void hand_037160(struct cpu *c)
{
  SYNC(0x037160);

  uint8_t mode = player_control_mode_read();
  m68k_flags_cmp8(c, TRIGGER_CONTROL_MODE, mode, (uint8_t)(mode - TRIGGER_CONTROL_MODE));
  if (mode != TRIGGER_CONTROL_MODE) {
    CHARGE(70 + 112 + 56 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(70 + 112 + 70);

  SYNC(0x037278);
  uint32_t object = c->a[0];
  level_object_state_write(object, DROP_STATE);
  object_slot_frame_write(object, DROP_FRAME);
  object_slot_velocity_x_write(object, 0);
  object_slot_velocity_y_write(object, DROP_VELOCITY_Y);
  uint16_t anchor_x = level_object_x_read(c->a[5]);
  level_object_x_write(object, anchor_x);
  uint16_t x = (uint16_t)(anchor_x + OFFSET_FROM_ANCHOR_X);
  level_object_x_write(object, x);
  m68k_flags_add16(c, OFFSET_FROM_ANCHOR_X, anchor_x, x);
  level_object_y_write(object, START_Y);
  m68k_flags_move16(c, START_Y);
  CHARGE(112 + 112 + 168 + 140 + 140 + 112 + 112);
  m68k_rts(c);
}
