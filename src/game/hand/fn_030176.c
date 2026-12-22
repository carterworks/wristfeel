#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define AWAITED_CUE 6
#define CUE_STATE 4

void hand_030176(struct cpu *c)
{
  SYNC(0x030176);

  uint32_t cue_pattern = (uint32_t)(int32_t)(int16_t)routine_460_cue_pattern;
  c->a[1] = cue_pattern;
  uint8_t cue = routine_460_cue_pattern_layout_cue_value_read(cue_pattern);
  c->d[0] = (c->d[0] & 0xFFFFFF00u) | cue;
  m68k_flags_cmp8(c, AWAITED_CUE, cue, (uint8_t)(cue - AWAITED_CUE));
  if (cue != AWAITED_CUE) {
    CHARGE(70 + 56 + 84 + 56 + 70 + 112);
    m68k_rts(c);
    return;
  }
  level_object_state_write(c->a[0], CUE_STATE);
  m68k_flags_move8(c, CUE_STATE);
  CHARGE(70 + 56 + 84 + 56 + 56 + 112 + 112);
  m68k_rts(c);
}
