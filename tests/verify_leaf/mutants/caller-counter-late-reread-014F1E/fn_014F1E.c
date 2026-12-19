#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define INDEX_MASK 0x1FEu
#define LINE_BUDGET 0x1FFu
#define ENTRY_BYTES 4u

static unsigned muls_extra_clocks(uint16_t factor)
{
  /* muls takes 2 more cycles for each 01 or 10 bit pair in the multiplier (with a 0 below bit 0). */
  uint16_t transitions = (uint16_t)((factor << 1) ^ factor);
  unsigned clocks = 0;
  for (; transitions != 0; transitions &= (uint16_t)(transitions - 1)) {
    clocks += 2 * 7;
  }
  return clocks;
}

void hand_014F1E(struct cpu *c)
{
  SYNC(0x014F1E);
  uint32_t wave = (uint32_t)(int32_t)(int16_t)rd16(c->a[3] + scanline_scroll_wave_band_wave);
  c->a[4] = wave;
  uint16_t plane_b = (uint16_t)(0 - rd16(plane_b_x));
  c->d[2] = (c->d[2] & 0xFFFF0000u) | plane_b;
  uint16_t phase = rd16(wave + scanline_wave_phase);
  uint16_t next_phase = (uint16_t)(phase + rd16(wave + scanline_wave_phase_step));
  c->d[1] = (c->d[1] & 0xFFFF0000u) | next_phase;
  wr16(wave + scanline_wave_phase, next_phase);
  uint16_t index = (uint16_t)(phase + phase);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | index;
  c->d[7] = (c->d[7] & 0xFFFF0000u) | LINE_BUDGET;
  c->a[2] = sine_table;
  c->d[3] = (c->d[3] & 0xFFFF0000u) | rd16(wave + scanline_wave_line_step);
  uint16_t amplitude = rd16(wave + scanline_wave_amplitude);
  c->d[4] = (c->d[4] & 0xFFFF0000u) | amplitude;
  c->a[5] = (uint32_t)(int32_t)(int16_t)(c->a[1] & 0xFFFFu);
  m68k_flags_move16(c, amplitude);
  /* add.w d0,d0 is the last instruction before the loop that sets X */
  c->x = (uint8_t)(((uint32_t)phase + phase) >> 16);
  CHARGE(70 + 84 + 84 + 28 + 84 + 28 + 84 + 84 + 28 + 56 + 84 + 84 + 84 + 28);

  for (;;) {
    SYNC(0x0152EA);
    index = (uint16_t)(c->d[0] & INDEX_MASK);
    c->d[0] = (c->d[0] & 0xFFFF0000u) | index;
    int16_t unit = (int16_t)rd16(c->a[2] + index);
    wr16(c->a[1], (uint16_t)(c->d[6] & 0xFFFFu));
    c->a[1] += 2;
    uint16_t factor = (uint16_t)(c->d[4] & 0xFFFFu);
    uint32_t product = (uint32_t)((int32_t)unit * (int16_t)factor);
    c->d[1] = product;
    m68k_flags_logic32(c, product);
    int multiply_clocks;
    multiply_clocks = 56;
    multiply_clocks += 98;
    multiply_clocks += 56;
    multiply_clocks += 266;
    multiply_clocks += (int)muls_extra_clocks(factor);
    CHARGE(multiply_clocks);
    SYNC(0x0152F6);

    uint16_t offset = (uint16_t)(((c->d[1] >> 16) & 0xFFFFu) + (c->d[2] & 0xFFFFu));
    c->d[1] = (c->d[1] << 16) | offset;
    wr16(c->a[1], offset);
    c->a[1] += 2;
    uint16_t step = (uint16_t)(c->d[3] & 0xFFFFu);
    c->d[0] = (c->d[0] & 0xFFFF0000u) | (uint16_t)((c->d[0] & 0xFFFFu) + step);
    uint16_t budget = (uint16_t)(c->d[7] & 0xFFFFu);
    uint16_t left = (uint16_t)(budget - step);
    c->d[7] = (c->d[7] & 0xFFFF0000u) | left;
    m68k_flags_sub16(c, step, budget, left);
    /* sub sets X like C */
    c->x = c->c;
    if (left & 0x8000u)
      break;
    uint16_t lines = (uint16_t)((c->d[5] & 0xFFFFu) - 1);
    c->d[5] = (c->d[5] & 0xFFFF0000u) | lines;
    if (lines == 0xFFFFu) {
      CHARGE(168 + 56 + 98 + 70 + 112);
      m68k_rts(c);
      return;
    }
    CHARGE(168 + 56 + 70);
  }

  uint16_t lines = (uint16_t)((c->d[5] & 0xFFFFu) - 1);
  c->d[5] = (c->d[5] & 0xFFFF0000u) | lines;
  if (lines & 0x8000u) {
    m68k_flags_sub16(c, 1, (uint16_t)(lines + 1), lines);
    /* subq sets X like C */
    c->x = c->c;
    CHARGE(168 + 70 + 28 + 70 + 112);
    m68k_rts(c);
    return;
  }
  uint16_t first = (uint16_t)(c->a[5] & 0xFFFFu);
  uint16_t current = (uint16_t)(c->a[1] & 0xFFFFu);
  uint16_t back = (uint16_t)(first - current);
  c->d[3] = (c->d[3] & 0xFFFF0000u) | back;
  m68k_flags_sub16(c, current, first, back);
  /* sub sets X like C */
  c->x = c->c;
  CHARGE(168 + 70 + 28 + 56 + 28 + 28);

  uint32_t copied_entries = 0;
  for (;;) {
    int late_entry = (copied_entries >> 8) >= 32;
    uint16_t prefetched_plane_a = 0;
    uint32_t next_source = c->a[1] + (uint32_t)(int16_t)(c->d[3] & 0xFFFFu);
    if (late_entry)
      prefetched_plane_a = rd16(next_source);
    SYNC(0x015310);
    uint32_t source = c->a[1] + (uint32_t)(int16_t)(c->d[3] & 0xFFFFu);
    uint16_t plane_a = late_entry ? prefetched_plane_a : rd16(source);
    copied_entries++;
    uint16_t repeated_b = rd16(source + scanline_scroll_entry_plane_b);
    c->d[1] = (c->d[1] & 0xFFFF0000u) | plane_a;
    c->d[2] = (c->d[2] & 0xFFFF0000u) | repeated_b;
    wr16(c->a[1], plane_a);
    wr16(c->a[1] + scanline_scroll_entry_plane_b, repeated_b);
    c->a[1] += ENTRY_BYTES;
    m68k_flags_move16(c, repeated_b);
    uint16_t remaining = (uint16_t)((c->d[5] & 0xFFFFu) - 1);
    c->d[5] = (c->d[5] & 0xFFFF0000u) | remaining;
    if (remaining == 0xFFFFu) {
      CHARGE(98 + 98 + 56 + 56 + 98 + 112);
      m68k_rts(c);
      return;
    }
    CHARGE(98 + 98 + 56 + 56 + 70);
  }
}
