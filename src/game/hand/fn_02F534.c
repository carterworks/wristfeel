#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STARTED_BIT 0x80
#define HIDDEN_BIT 0x02
#define PRIORITY_BIT 0x10
#define START_TILE_BASE 0x6314
#define START_UNREAD_WORD 0x15
#define CONTACT_PAIR_START 0x7F7F
#define START_FRAME 2

void hand_02F534(struct cpu *c)
{
  SYNC(0x02F534);

  uint32_t object = c->a[0];
  uint8_t state = level_object_state_read(object);
  level_object_state_write(object, (uint8_t)(state | STARTED_BIT));
  c->z = (uint8_t)((state & STARTED_BIT) == 0);
  if (state & STARTED_BIT) {
    CHARGE(70 + 140 + 70 + 112);
    m68k_rts(c);
    return;
  }
  object_slot_script_write(object, routine_94_sprite_script);
  object_slot_tile_base_write(object, START_TILE_BASE);
  side_attached_object_layout_unread_1_write(object, START_UNREAD_WORD);
  wr16(object + level_object_contact_countdown, CONTACT_PAIR_START);
  m68k_flags_move16(c, CONTACT_PAIR_START);
  uint8_t flags = object_slot_flags_read(object);
  object_slot_flags_write(object, (uint8_t)(flags & ~HIDDEN_BIT));
  c->z = (uint8_t)((flags & HIDDEN_BIT) == 0);
  CHARGE(70 + 140 + 56 + 168 + 112 + 112 + 112 + 140);

  SYNC(0x02F61A);

  object = c->a[0];
  object_slot_flags_write(object, (uint8_t)(object_slot_flags_read(object) | PRIORITY_BIT));
  uint8_t frame = object_slot_frame_read(object);
  c->d[0] = frame;
  object_slot_frame_write(object, START_FRAME);
  side_attached_object_layout_left_side_write(object, frame);
  uint16_t object_word = (uint16_t)object;
  if (frame != 0) {
    side_part_left_object_write(object_word);
    CHARGE(140 + 28 + 84 + 112 + 84 + 84 + 56 + 84 + 70 + 112);
  } else {
    side_part_right_object_write(object_word);
    CHARGE(140 + 28 + 84 + 112 + 84 + 84 + 70 + 84 + 112);
  }
  m68k_flags_move16(c, object_word);
  m68k_rts(c);
}
