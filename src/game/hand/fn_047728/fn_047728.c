#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define QUARTER_TURN 0x40
#define ANGLE_OFFSET_MASK 0x1FE
#define QUARTER_PERIOD_BYTES 0x80
#define SCALE_SHIFT 6

void hand_047728(struct cpu *c)
{
  SYNC(0x047728);

  uint16_t angle_offset = (uint16_t)(((uint16_t)(c->d[0] + QUARTER_TURN) * 2) & ANGLE_OFFSET_MASK);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | angle_offset;
  c->a[1] = sine_table + QUARTER_PERIOD_BYTES;
  uint16_t sample = rd16(c->a[1] + angle_offset);
  uint16_t offset = (uint16_t)((int16_t)sample >> SCALE_SHIFT);
  c->d[3] = offset;
  wave_object_x_wave_offset_write(c->a[0], offset);
  /* X keeps the last bit the asr.w #6 shifted out. */
  c->x = (uint8_t)((sample >> (SCALE_SHIFT - 1)) & 1);
  m68k_flags_move16(c, offset);

  CHARGE(56 + 28 + 56 + 28 + 84 + 98 + 42 + 84 + 84 + 112);
  m68k_rts(c);
}
