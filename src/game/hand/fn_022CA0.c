#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PHASE_MASK 0x7F
#define HALF_TURN 0x40
#define MIRROR_BASE 0x7F

void hand_022CA0(struct cpu *c)
{
  SYNC(0x022CA0);

  uint16_t phase = (uint16_t)(rd8(c->a[5] + object_y_fixed_layout_high_byte) & PHASE_MASK);
  if (phase < HALF_TURN) {
    CHARGE(28 + 84 + 56 + 56 + 70 + 42 + 14 + 98 + 28 + 84 + 84 + 112);
  } else {
    phase = (uint16_t)(MIRROR_BASE - phase);
    CHARGE(28 + 84 + 56 + 56 + 56 + 56 + 28 + 42 + 14 + 98 + 28 + 84 + 84 + 112);
  }
  uint16_t wave_index = (uint16_t)(phase / 2);
  uint16_t offset = (uint16_t)(int16_t)(int8_t)rd8(routine_1f0_wave_offset_table + wave_index);
  uint16_t base_y = gameplay_shared_counter_1_read();
  uint16_t y = (uint16_t)(offset + base_y);
  wr16(c->a[0] + object_slot_position_y, y);

  c->d[0] = y;
  m68k_flags_move16(c, y);
  /* X comes from the add of the base y: ext and move leave it alone. */
  c->x = (uint8_t)((uint32_t)offset + base_y > 0xFFFF);
  m68k_rts(c);
}
