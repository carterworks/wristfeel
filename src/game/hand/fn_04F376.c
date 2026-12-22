#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NEXT_STEP 4
#define PHASE_FRAME_MASK 7
#define PHASE_COUNT_MASK 7

static uint32_t with_low_word(uint32_t reg, uint16_t low_word)
{
  return (reg & 0xFFFF0000u) | low_word;
}

static uint32_t with_low_byte(uint32_t reg, uint8_t low_byte)
{
  return (reg & 0xFFFFFF00u) | low_byte;
}

void hand_04F376(struct cpu *c)
{
  SYNC(0x04F376);

  uint8_t palette_step = effect_step_bytes_layout_palette_step_read(effect_step_bytes);
  c->d[0] = with_low_byte(c->d[0], palette_step);
  CHARGE(70 + 84 + 84);
  if (palette_step == effect_step_bytes_layout_pending_read(effect_step_bytes)) {
    CHARGE(70);
  } else {
    frame_step_controller_step_write((uint8_t)(frame_step_controller_step_read() + NEXT_STEP));
    effect_step_bytes_layout_pending_write(effect_step_bytes, palette_step);
    uint16_t countdown_before = frame_step_controller_countdown_read();
    uint16_t countdown = (uint16_t)(countdown_before - 1);
    frame_step_controller_countdown_write(countdown);
    c->d[0] = with_low_word(c->d[0], countdown);
    uint16_t step_bytes_word = rd16(effect_step_bytes);
    m68k_flags_sub16(c, 1, countdown_before, countdown);
    m68k_flags_cmp16(c, step_bytes_word, countdown, (uint16_t)(countdown - step_bytes_word));
    CHARGE(56 + 112 + 140 + 112 + 84 + 84);

    SYNC(0x04F402);

    if (countdown == step_bytes_word) {
      CHARGE(70);
    } else {
      uint8_t new_step = (uint8_t)countdown;
      effect_step_bytes_layout_palette_step_write(effect_step_bytes, new_step);
      effect_step_bytes_layout_pending_write(effect_step_bytes, new_step);
      c->a[1] = (uint32_t)(int32_t)(int16_t)frame_step_controller_object_read();
      wr8(c->a[1] + object_slot_signal_flags, new_step);
      CHARGE(56 + 84 + 84 + 56 + 56 + 84);
    }
  }

  uint16_t frame_phase = (uint16_t)(frame_counter_read() & PHASE_FRAME_MASK);
  c->d[0] = with_low_word(c->d[0], frame_phase);
  CHARGE(84 + 56);
  if (frame_phase != 0) {
    m68k_flags_logic16(c, frame_phase);
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }
  uint16_t phase_before = frame_step_controller_phase_read();
  uint16_t phase = (uint16_t)(phase_before + 1);
  m68k_flags_add16(c, 1, phase_before, phase);
  phase &= PHASE_COUNT_MASK;
  frame_step_controller_phase_write(phase);
  m68k_flags_logic16(c, phase);
  CHARGE(56 + 112 + 140 + 112);
  m68k_rts(c);
}
