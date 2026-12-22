#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define RISE_STEP 0x10000
#define TOP_Y 0x200
#define NEXT_STATE 0x14

void hand_01187E(struct cpu *c)
{
  SYNC(0x01187E);

  uint32_t rise = scene_3_moving_y_fixed_read();
  uint32_t raised = rise + RISE_STEP;
  scene_3_moving_y_fixed_write(raised);
  m68k_flags_add32(c, RISE_STEP, rise, raised);

  uint16_t y = rd16(scene_3_moving_y_fixed);
  CHARGE(70 + 224 + 84 + 56 + 84 + 112);
  if ((int16_t)y < TOP_Y) {
    CHARGE(70);
  } else {
    y = TOP_Y;
    scene_3_state_write(NEXT_STATE);
    level_script_flags_write(0);
    CHARGE(56 + 56 + 112 + 112);
  }

  c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
  wr16(gameplay_shared_value, y);
  m68k_flags_move16(c, y);

  m68k_rts(c);
}
