#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define HIGHEST_FLASH_Y 0x210
#define FRAME_PHASE_MASK 0x03
#define UNUSED_PHASE 3
#define UNUSED_PHASE_REPLACEMENT 1

void hand_045F2E(struct cpu *c)
{
  SYNC(0x045F2E);

  CHARGE(70 + 84);
  uint8_t moved_once = scene_3_moved_once_read();
  m68k_flags_logic8(c, moved_once);
  if (moved_once == 0) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t moving_y = scene_3_moving_y_read();
  m68k_flags_cmp16(c, HIGHEST_FLASH_Y, moving_y, (uint16_t)(moving_y - HIGHEST_FLASH_Y));
  CHARGE(56 + 112);
  if ((int16_t)moving_y > HIGHEST_FLASH_Y) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t phase = (uint16_t)(frame_counter_read() & FRAME_PHASE_MASK);
  m68k_flags_cmp16(c, UNUSED_PHASE, phase, (uint16_t)(phase - UNUSED_PHASE));
  CHARGE(56 + 84 + 56 + 56);
  if (phase == UNUSED_PHASE) {
    phase = UNUSED_PHASE_REPLACEMENT;
    m68k_flags_move16(c, phase);
    CHARGE(56 + 56);
  } else {
    CHARGE(70);
  }
  c->d[0] = (c->d[0] & 0xFFFF0000u) | phase;

  SYNC(0x045FE4);
  uint32_t step_bytes = (uint32_t)(int16_t)effect_step_bytes;
  c->a[1] = step_bytes;
  wr32(step_bytes, 0);
  wr8(step_bytes + phase, 1);
  m68k_flags_move8(c, 1);
  CHARGE(56 + 140 + 126 + 112);
  m68k_rts(c);
}
