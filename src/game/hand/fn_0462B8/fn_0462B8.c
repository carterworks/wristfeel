#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define DRIFT_X_BIT 0x08u
#define DRIFT_Y_BIT 0x80u
#define DRIFT_SPEED_X 0x40
#define DRIFT_SPEED_Y 0x30

static void charge_drift(struct cpu *c, int bit_set)
{
  CHARGE(112);
  if (bit_set)
    CHARGE(56 + 112 + 70);
  else
    CHARGE(70 + 112);
}

void hand_0462B8(struct cpu *c)
{
  SYNC(0x0462B8);

  int moving_right = (rd8(frame_counter) & DRIFT_X_BIT) != 0;
  object_slot_velocity_x_write(c->a[0], (uint16_t)(moving_right ? DRIFT_SPEED_X : -DRIFT_SPEED_X));

  int moving_down = (frame_counter_layout_low_byte_read(frame_counter) & DRIFT_Y_BIT) != 0;
  uint16_t velocity_y = (uint16_t)(moving_down ? DRIFT_SPEED_Y : -DRIFT_SPEED_Y);
  object_slot_velocity_y_write(c->a[0], velocity_y);
  m68k_flags_move16(c, velocity_y);

  CHARGE(70 + 112);
  charge_drift(c, moving_right);
  charge_drift(c, moving_down);
  m68k_rts(c);
}
