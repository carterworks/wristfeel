#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FIRST_STAGES_LAST 1
#define SHARED_Y_OFFSET 0x18
#define CAMERA_Y_OFFSET 0x60

void hand_02B8BA(struct cpu *c)
{
  SYNC(0x02B8BA);

  uint16_t stage = routine_5b8_stage_read();
  m68k_flags_cmp16(c, FIRST_STAGES_LAST, stage, (uint16_t)(stage - FIRST_STAGES_LAST));
  uint16_t base;
  uint16_t offset;
  if ((int16_t)stage > FIRST_STAGES_LAST) {
    base = rd16(gameplay_shared_value);
    offset = SHARED_Y_OFFSET;
    CHARGE(84 + 56 + 56 + 84 + 56 + 84 + 112);
  } else {
    base = rd16(camera_y);
    offset = CAMERA_Y_OFFSET;
    CHARGE(84 + 56 + 70 + 84 + 56 + 84 + 112);
  }
  uint16_t y = (uint16_t)(base + offset);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
  m68k_flags_add16(c, offset, base, y);
  level_object_y_write(c->a[0], y);
  m68k_flags_move16(c, y);
  m68k_rts(c);
}
