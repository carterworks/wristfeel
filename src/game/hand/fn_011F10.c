#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NORMAL_STEP 0x4000u
#define FAST_STAGE 4
#define FAST_STEP 0x12000u

void hand_011F10(struct cpu *c)
{
  SYNC(0x011F10);

  uint16_t stage = scene_5_stage_read();
  uint32_t step = NORMAL_STEP;
  CHARGE(84 + 84 + 56);
  if (stage == FAST_STAGE) {
    step = FAST_STEP;
    CHARGE(56 + 84);
  } else {
    CHARGE(70);
  }
  c->d[1] = step;

  uint16_t row_offset = (uint16_t)(stage + stage);
  uint16_t limit = rd16(scene_5_stage_limit_table + (uint32_t)(int32_t)(int16_t)row_offset);
  uint16_t shared = rd16(gameplay_shared_value);
  CHARGE(28 + 98 + 84);
  if ((int16_t)limit <= (int16_t)shared) {
    c->d[0] = (c->d[0] & 0xFFFF0000u) | limit;
    m68k_flags_cmp16(c, shared, limit, (uint16_t)(limit - shared));
    /* X survives from doubling the stage: cmp leaves X alone. */
    c->x = (uint8_t)(stage >> 15);
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }

  uint32_t fixed = scene_5_shared_value_fixed_read();
  uint32_t raised = fixed + step;
  scene_5_shared_value_fixed_write(raised);
  m68k_flags_add32(c, step, fixed, raised);
  uint8_t carry = c->x;
  uint16_t value = rd16(scene_5_shared_value_fixed);
  wr16(gameplay_shared_value, value);

  c->d[0] = (c->d[0] & 0xFFFF0000u) | value;
  m68k_flags_move16(c, value);
  /* X survives from the long add: the moves after it leave X alone. */
  c->x = carry;
  CHARGE(56 + 168 + 84 + 84 + 112);
  m68k_rts(c);
}
