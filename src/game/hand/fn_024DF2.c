#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define WALK_PHASE_BIT 0x80u
#define PHASE_FRAME_MASK 0x7Fu
#define VELOCITY_CHOICE_MASK 3u

void hand_024DF2(struct cpu *c)
{
  SYNC(0x024DF2);

  uint8_t frame_low = frame_counter_layout_low_byte_read(frame_counter);
  int standing = (frame_low & WALK_PHASE_BIT) == 0;
  if (standing) {
    object_slot_velocity_x_write(c->a[0], 0);
    m68k_flags_move16(c, 0);
    CHARGE(112 + 56 + 112 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t phase_frame = (uint16_t)(frame_counter_read() & PHASE_FRAME_MASK);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | phase_frame;
  m68k_flags_logic16(c, phase_frame);
  CHARGE(112 + 70 + 84 + 56);
  if (phase_frame != 0) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t choice = (uint16_t)(rd16(random_value) & VELOCITY_CHOICE_MASK);
  uint16_t table_offset = (uint16_t)(choice + choice);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | table_offset;
  c->x = 0;
  uint16_t velocity = (uint16_t)rd16(random_walk_velocity_x_table + table_offset);
  object_slot_velocity_x_write(c->a[0], velocity);
  m68k_flags_move16(c, velocity);
  CHARGE(56 + 84 + 56 + 28 + 154 + 112);
  m68k_rts(c);
}
