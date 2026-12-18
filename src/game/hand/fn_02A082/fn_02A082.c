#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SIGNALLED 1

void hand_02A082(struct cpu *c)
{
  SYNC(0x02A082);

  uint32_t object = c->a[0];
  uint8_t group = rd8(object + counted_group_object_group_index);
  /* movea.w of a short address: the register holds it sign-extended. */
  uint32_t act_byte_address = (uint32_t)(int32_t)(int16_t)act_parameter_bytes + group;
  uint8_t act_byte = rd8(act_byte_address);

  c->a[1] = act_byte_address;
  c->d[0] = group;
  if (act_byte == 0) {
    m68k_flags_logic8(c, act_byte);
    CHARGE(56 + 28 + 84 + 56 + 56 + 70 + 112);
  } else {
    object_slot_signal_flags_write(object, SIGNALLED);
    m68k_flags_move16(c, SIGNALLED);
    CHARGE(56 + 28 + 84 + 56 + 56 + 56 + 112 + 112);
  }
  m68k_rts(c);
}
