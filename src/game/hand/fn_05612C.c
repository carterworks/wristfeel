#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_05612C(struct cpu *c)
{
  SYNC(0x05612C);

  uint32_t choice_offset = (uint32_t)scene_id_read() * 2;
  c->d[0] = choice_offset;
  uint32_t choice = scene_interrupt_choice_table + choice_offset;
  c->a[2] = choice;

  uint8_t hint_offset = rd8(choice + scene_interrupt_choice_hint_offset);
  hint_trampoline_layout_target_write(hint_trampoline,
                                      rd32(scene_hint_handler_table + hint_offset));

  uint8_t vint_offset = rd8(choice + scene_interrupt_choice_vint_offset);
  c->d[1] = vint_offset;
  uint32_t callback = rd32(scene_vint_callback_table + vint_offset);
  vint_frame_callback_write(callback);

  m68k_flags_move32(c, callback);
  /* X comes from add.w d0,d0 on a byte, which never carries. */
  c->x = 0;

  CHARGE(28 + 84 + 28 + 84 + 28 + 84 + 210 + 84 + 210 + 112);
  m68k_rts(c);
}
