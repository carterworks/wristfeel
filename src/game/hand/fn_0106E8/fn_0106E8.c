#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STATE_STEP 4
#define NEXT_FRAME 3

void hand_0106E8(struct cpu *c)
{
  SYNC(0x0106E8);

  uint32_t object = c->a[0];
  level_object_state_write(object, (uint8_t)(level_object_state_read(object) + STATE_STEP));
  object_slot_frame_write(object, NEXT_FRAME);

  uint16_t velocity = object_slot_velocity_x_read(object);
  uint16_t halved = (uint16_t)((int16_t)velocity >> 1);
  object_slot_velocity_x_write(object, halved);

  c->d[0] = (c->d[0] & 0xFFFF0000u) | halved;
  m68k_flags_move16(c, halved);
  /* X keeps the bit the halving shifted out: the store after it leaves X alone. */
  c->x = (uint8_t)(velocity & 1u);

  CHARGE(70 + 112 + 112 + 84 + (42 + 14) + 84 + 112);
  m68k_rts(c);
}
