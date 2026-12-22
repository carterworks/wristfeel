#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STARTED_BIT 0x80
#define WAITING_FRAME 0x15
#define RELEASE_PHASE 2
#define RELEASED_STATE 4
#define TIMEOUT_FRAMES 0x60
#define TIMED_OUT_STATE 1

void hand_021B8E(struct cpu *c)
{
  SYNC(0x021B8E);

  uint32_t object = c->a[0];
  uint8_t state = rd8(object + object_slot_state);
  wr8(object + object_slot_state, state | STARTED_BIT);
  c->z = (uint8_t)((state & STARTED_BIT) == 0);
  CHARGE(70 + 140);
  if (state & STARTED_BIT) {
    CHARGE(70);
  } else {
    wr8(object + object_slot_frame, WAITING_FRAME);
    wr16(object + routine_40c_object_state_frames, 0);
    CHARGE(56 + 112 + 112);
  }

  uint16_t phase = routine_40c_phase_read();
  CHARGE(112);
  if (phase == RELEASE_PHASE) {
    wr8(object + object_slot_state, RELEASED_STATE);
    m68k_flags_move8(c, RELEASED_STATE);
    CHARGE(56 + 112 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t frames = rd16(object + routine_40c_object_state_frames);
  CHARGE(70 + 112);
  if ((int16_t)frames < TIMEOUT_FRAMES) {
    m68k_flags_cmp16(c, TIMEOUT_FRAMES, frames, (uint16_t)(frames - TIMEOUT_FRAMES));
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }

  wr8(object + object_slot_state, TIMED_OUT_STATE);
  m68k_flags_move8(c, TIMED_OUT_STATE);
  CHARGE(56 + 112 + 112);
  m68k_rts(c);
}
