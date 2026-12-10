#include "names.h"
#include "stage2.h"

#define STEP 6
#define FACING_LEFT 0x01

int8_t object_step_against_motion(object_slot object)
{
  int16_t velocity = (int16_t)object_slot_velocity_x_read(object);
  if (velocity < 0)
    return STEP;
  if (velocity > 0)
    return -STEP;
  return (object_slot_facing_read(object) & FACING_LEFT) ? STEP : -STEP;
}
