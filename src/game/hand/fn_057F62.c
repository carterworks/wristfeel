#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define START_BUTTON 0x80u
#define STATE_STEP 4
#define DROP_VELOCITY 0x400u
#define CLEARED_WORDS 0x30u
#define STEPS 0x0Fu
#define TIMER_RAN_OUT 0xFFu

void hand_057F62(struct cpu *c)
{
  SYNC(0x057F62);
  uint32_t object = c->a[0];
  uint16_t timer = level_scene_object_timer_read(object);
  uint16_t remaining = (uint16_t)(timer - 1);
  level_scene_object_timer_write(object, remaining);
  /* subq sets X like C */
  c->x = (uint8_t)(timer == 0);
  if (remaining & 0x8000u) {
    object_pair_position_layout_flag_write(object_pair_position, TIMER_RAN_OUT);
    m68k_flags_move8(c, TIMER_RAN_OUT);
    CHARGE(70 + 112 + 70 + 112 + 112);
    m68k_rts(c);
    return;
  }
  uint8_t held = pad_state_bytes_held_read(pad1_state);
  if ((held & START_BUTTON) == 0) {
    m68k_flags_sub16(c, 1, timer, remaining);
    c->z = 1;
    CHARGE(70 + 112 + 56 + 112 + 56 + 112);
    m68k_rts(c);
    return;
  }

  uint8_t state = rd8(object + object_slot_state);
  wr8(object + object_slot_state, (uint8_t)(state + STATE_STEP));
  level_scene_dismiss_flag_write(0);
  object_slot_velocity_y_write(object, DROP_VELOCITY);
  c->d[0] = 0;
  c->a[2] = (uint32_t)(int16_t)palette_saved_copy;
  c->d[7] = CLEARED_WORDS - 1;
  m68k_flags_move32(c, CLEARED_WORDS - 1);
  /* addq.b is the last instruction before the loop that sets X */
  c->x = (uint8_t)(((uint32_t)state + STATE_STEP) >> 8);
  CHARGE(70 + 112 + 56 + 112 + 70 + 112 + 112 + 112 + 28 + 56 + 28);

  for (;;) {
    SYNC(0x05809A);
    wr16(c->a[2], (uint16_t)(c->d[0] & 0xFFFFu));
    c->a[2] += 2;
    m68k_flags_move16(c, c->d[0] & 0xFFFFu);
    uint16_t count = (uint16_t)((c->d[7] & 0xFFFFu) - 1);
    c->d[7] = (c->d[7] & 0xFFFF0000u) | count;
    if (count == 0xFFFFu) {
      CHARGE(56 + 98);
      break;
    }
    CHARGE(56 + 70);
  }

  level_scene_object_steps_left_write(c->a[0], STEPS);
  level_scene_object_timer_write(c->a[0], 0);
  m68k_flags_move16(c, 0);
  CHARGE(112 + 112 + 112);
  m68k_rts(c);
}
