#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define RISE_STEP_FIXED 0x20000u
#define RISE_LIMIT 0x2A0
#define FINISHED_STATE 0x24

void hand_01188E(struct cpu *c)
{
  SYNC(0x01188E);

  uint32_t rise = scene_3_moving_y_fixed_read();
  uint32_t next_rise = rise + RISE_STEP_FIXED;
  scene_3_moving_y_fixed_write(next_rise);
  m68k_flags_add32(c, RISE_STEP_FIXED, rise, next_rise);

  uint16_t height = (uint16_t)(next_rise >> 16);
  int charge;
  charge = 70 + 224 + 84 + 56;
  if ((int16_t)height < RISE_LIMIT) {
    charge += 70;
  } else {
    height = RISE_LIMIT;
    scene_3_state_write(FINISHED_STATE);
    charge += 56 + 56 + 112;
  }
  c->d[0] = (c->d[0] & 0xFFFF0000u) | height;
  wr16(gameplay_shared_value, height);
  m68k_flags_move16(c, height);
  charge += 84 + 112;
  CHARGE(charge);
  m68k_rts(c);
}
