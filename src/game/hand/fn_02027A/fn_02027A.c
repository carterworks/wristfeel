#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STATE_ACTIVE_BIT 0x80u

void hand_02027A(struct cpu *c)
{
  SYNC(0x02027A);

  uint32_t object = c->a[0];
  uint16_t frames = state_timer_object_state_frames_read(object);
  uint16_t next_frames = (uint16_t)(frames + 1);
  state_timer_object_state_frames_write(object, next_frames);
  /* X stays from the addq that counted the frame; each exit's test sets the rest. */
  m68k_flags_add16(c, 1, frames, next_frames);

  uint8_t state = rd8(object + object_slot_state);
  if (state == 0) {
    m68k_flags_move8(c, state);
    CHARGE(112 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }
  uint8_t held = rd8(object + object_slot_signal_flags);
  if (held != 0) {
    m68k_flags_move8(c, held);
    CHARGE(112 + 84 + 56 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint8_t resume_state = state_timer_object_resume_state_read(object);
  wr8(object + object_slot_state, resume_state);
  wr8(object + object_slot_state, (uint8_t)(resume_state & (uint8_t)~STATE_ACTIVE_BIT));
  uint16_t signal = object_slot_signal_flags_read(object);
  m68k_flags_move16(c, signal);
  if (signal == 0) {
    CHARGE(112 + 84 + 56 + 84 + 56 + 140 + 140 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(112 + 84 + 56 + 84 + 56 + 140 + 140 + 84 + 56 + 84);
  m68k_jump_to(c, 0x042472, 0x02029C);
}
