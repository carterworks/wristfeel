#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define REPEAT_MOVING_STATE 4
#define FINISHED_STATE 0x24
#define DONE 1
#define FINAL_HEIGHT 0x2A0
#define FINAL_HEIGHT_FIXED 0x2A00000u

void hand_011632(struct cpu *c)
{
  SYNC(0x011632);

  uint16_t wait = rd16(scene_3_moving_y_fixed);
  m68k_flags_move16(c, wait);
  if (wait != 0) {
    CHARGE(70 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  scene_3_moving_state_write(REPEAT_MOVING_STATE);
  uint8_t repeats = scene_3_repeat_count_read();
  uint8_t remaining = (uint8_t)(repeats - 1);
  scene_3_repeat_count_write(remaining);
  m68k_flags_sub8(c, 1, repeats, remaining);
  if (remaining != 0) {
    CHARGE(70 + 84 + 56 + 112 + 112 + 70 + 112);
    m68k_rts(c);
    return;
  }

  scene_3_moving_state_write(FINISHED_STATE);
  scene_3_done_flag_write(DONE);
  hint_trampoline_layout_target_write(hint_trampoline, hint_palette_upload_oneshot_addr);
  m68k_flags_move32(c, hint_palette_upload_oneshot_addr);
  CHARGE(70 + 84 + 56 + 112 + 112 + 56 + 112 + 112 + 168);

  SYNC(0x01180C);
  vint_frame_callback_write(scene_3_vint_frame_callback_addr);
  wr16(gameplay_shared_value, FINAL_HEIGHT);
  gameplay_shared_counter_1_write(FINAL_HEIGHT);
  scene_3_moving_y_fixed_write(FINAL_HEIGHT_FIXED);
  scene_3_state_write(FINISHED_STATE);
  m68k_flags_move16(c, FINISHED_STATE);
  CHARGE(168 + 112 + 112 + 168 + 112 + 112);
  m68k_rts(c);
}
