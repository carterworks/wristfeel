#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define TIMER_RELOAD 2
#define LAST_STEP 1
#define ROW_LONGS 2
#define PALETTE_CHANGED_BIT 0x01

static uint32_t with_low_word(uint32_t reg, uint16_t low_word)
{
  return (reg & 0xFFFF0000u) | low_word;
}

void hand_057404(struct cpu *c)
{
  SYNC(0x057404);

  uint16_t timer = palette_toggle_timer_read();
  uint16_t remaining = (uint16_t)(timer - 1);
  c->d[0] = with_low_word(c->d[0], remaining);
  m68k_flags_sub16(c, 1, timer, remaining);
  if ((int16_t)remaining >= 0) {
    palette_toggle_timer_write(remaining);
    m68k_flags_move16(c, remaining);
    CHARGE(84 + 28 + 70 + 84 + 112);
    m68k_rts(c);
    return;
  }
  palette_toggle_timer_write(TIMER_RELOAD);
  uint16_t step = palette_toggle_step_read();
  uint16_t next_step = (uint16_t)(step + 1);
  int clocks = 0;
  clocks += 84 + 28 + 56 + 112 + 84 + 28 + 56;
  if ((int16_t)next_step > LAST_STEP) {
    next_step = 0;
    c->d[0] = 0;
    clocks += 56 + 28;
  } else {
    clocks += 70;
  }
  palette_toggle_step_write(next_step);
  uint16_t pointer_offset = (uint16_t)(next_step * 4);
  c->d[0] = with_low_word(c->d[0], pointer_offset);
  m68k_flags_add16(c, (uint16_t)(next_step * 2), (uint16_t)(next_step * 2), pointer_offset);
  c->a[1] =
      rd32(palette_toggle_line0_colours_12_15_table + (uint32_t)(int32_t)(int16_t)pointer_offset);
  c->a[2] = (uint32_t)(int32_t)(int16_t)(uint16_t)(palette_saved_copy +
                                                   palette_saved_copy_layout_line0_colours_12_13);
  c->d[7] = ROW_LONGS - 1;
  m68k_flags_move32(c, c->d[7]);
  clocks += 84 + 28 + 28 + 126 + 56 + 28;
  CHARGE(clocks);

  for (;;) {
    SYNC(0x057432);

    uint32_t colours = rd32(c->a[1]);
    c->a[1] += 4;
    wr32(c->a[2], colours);
    c->a[2] += 4;
    m68k_flags_move32(c, colours);
    uint16_t longs_left = (uint16_t)((uint16_t)c->d[7] - 1);
    c->d[7] = with_low_word(c->d[7], longs_left);
    if (longs_left == 0xFFFF) break;
    CHARGE(140 + 70);
  }
  uint8_t slot_bits = level_scene_slot_bits_read();
  level_scene_slot_bits_write((uint8_t)(slot_bits | PALETTE_CHANGED_BIT));
  c->z = (uint8_t)((slot_bits & PALETTE_CHANGED_BIT) == 0);
  CHARGE(140 + 98 + 140 + 112);
  m68k_rts(c);
}
