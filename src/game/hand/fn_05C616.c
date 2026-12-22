#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define WAVE_ENABLED_BIT 0x01
#define WAVE_TIMER_RELOAD 3
#define LAST_WAVE_STEP 0x17
#define LAST_RISING_STEP 0x0B
#define WAVE_ROW_SHIFT 5
#define PALETTE_LINE_BYTES 0x20
#define PALETTE_LINE_COLOURS 16

static uint32_t with_low_word(uint32_t reg, uint32_t value)
{
  return (reg & 0xFFFF0000u) | (value & 0xFFFFu);
}

void hand_05C616(struct cpu *c)
{
  SYNC(0x05C616);

  int enabled = (scene_flags_read() & WAVE_ENABLED_BIT) != 0;
  c->z = (uint8_t)!enabled;
  if (!enabled) {
    CHARGE(112 + 70 + 112);
    m68k_rts(c);
    return;
  }
  uint16_t timer = palette_wave_timer_read();
  uint16_t counted = (uint16_t)(timer - 1);
  palette_wave_timer_write(counted);
  m68k_flags_sub16(c, 1, timer, counted);
  if ((int16_t)counted >= 0) {
    CHARGE(112 + 56 + 112 + 70 + 112);
    m68k_rts(c);
    return;
  }

  palette_wave_timer_write(WAVE_TIMER_RELOAD);
  uint16_t previous = palette_wave_step_read();
  uint16_t step = (uint16_t)(previous + 1);
  m68k_flags_add16(c, 1, previous, step);
  m68k_flags_cmp16(c, LAST_WAVE_STEP, step, (uint16_t)(step - LAST_WAVE_STEP));
  CHARGE(112 + 56 + 112 + 56 + 112 + 84 + 28 + 56);
  if ((int16_t)step <= LAST_WAVE_STEP) {
    CHARGE(70);
  } else {
    step = 0;
    m68k_flags_move16(c, 0);
    CHARGE(56 + 56);
  }
  c->d[0] = with_low_word(c->d[0], step);

  SYNC(0x05C63A);
  palette_wave_step_write(step);
  CHARGE(84 + 56);
  uint16_t row = step;
  if ((int16_t)step <= LAST_RISING_STEP) {
    CHARGE(70);
  } else {
    c->d[1] = LAST_WAVE_STEP;
    row = (uint16_t)(LAST_WAVE_STEP - step);
    c->d[1] = with_low_word(c->d[1], row);
    CHARGE(56 + 28 + 28 + 28);
  }
  uint16_t row_offset = (uint16_t)(row << WAVE_ROW_SHIFT);
  c->d[0] = with_low_word(c->d[0], row_offset);
  c->x = (uint8_t)((row >> (16 - WAVE_ROW_SHIFT)) & 1u);
  c->a[1] = palette_line1_wave_table + (uint32_t)(int32_t)(int16_t)row_offset;
  /* lea of an absolute short address sign-extends it, so a2 carries the high byte. */
  c->a[2] = (uint32_t)(int32_t)(int16_t)(palette_buffer + PALETTE_LINE_BYTES);
  c->d[7] = PALETTE_LINE_COLOURS - 1;
  m68k_flags_move32(c, PALETTE_LINE_COLOURS - 1);
  CHARGE(112 + 84 + 56 + 28);

  for (;;) {
    SYNC(0x05C656);
    uint16_t colour = (uint16_t)rd16(c->a[1]);
    c->a[1] += 2;
    wr16(c->a[2], colour);
    c->a[2] += 2;
    m68k_flags_move16(c, colour);
    uint16_t count = (uint16_t)((c->d[7] & 0xFFFFu) - 1u);
    c->d[7] = with_low_word(c->d[7], count);
    if (count == 0xFFFFu) {
      CHARGE(84 + 98 + 112);
      m68k_rts(c);
      return;
    }
    CHARGE(84 + 70);
  }
}
