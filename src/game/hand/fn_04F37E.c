#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PHASE_FRAME_MASK 7u
#define PHASE_COUNT_MASK 7u

void hand_04F37E(struct cpu *c)
{
  SYNC(0x04F37E);

  CHARGE(70 + 84);
  if (rd8(effect_step_bytes) == 0) {
    CHARGE(70);
  } else {
    CHARGE(56 + 84);
    if (frame_step_controller_object_flag_read() == 0) {
      CHARGE(70);
    } else {
      frame_step_controller_step_write(0);
      CHARGE(56 + 112);
    }
  }

  uint16_t phase_frame = (uint16_t)(frame_counter_read() & PHASE_FRAME_MASK);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | phase_frame;
  CHARGE(84 + 56);
  if (phase_frame != 0) {
    m68k_flags_logic16(c, phase_frame);
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t phase = frame_step_controller_phase_read();
  c->x = phase == 0xFFFFu;
  uint16_t next_phase = (uint16_t)((uint16_t)(phase + 1) & PHASE_COUNT_MASK);
  frame_step_controller_phase_write(next_phase);
  m68k_flags_logic16(c, next_phase);
  CHARGE(56 + 112 + 140 + 112);
  m68k_rts(c);
}
