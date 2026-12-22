#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FRAME_STEPPED_BIT 0x04

void hand_055EEA(struct cpu *c)
{
  SYNC(0x055EEA);
  uint32_t object = c->a[0];
  uint16_t animation = object_slot_animation_read(object);
  uint32_t animation_entry = c->a[1] + (uint32_t)(int32_t)(int16_t)animation;
  uint32_t record = c->a[1] + (uint32_t)(int32_t)(int16_t)rd16(animation_entry);
  c->a[1] = record;
  uint8_t timer = object_slot_frame_timer_read(object);
  uint8_t counted = (uint8_t)(timer + 1);
  m68k_flags_add8(c, 1, timer, counted);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | (animation & 0xFF00u) | counted;
  uint8_t duration = animation_record_frame_duration_read(record);
  m68k_flags_cmp8(c, duration, counted, (uint8_t)(counted - duration));
  if (counted < duration) {
    object_slot_frame_timer_write(object, counted);
    m68k_flags_move8(c, counted);
      CHARGE(84 + 126 + 84 + 28 + 84 + 70 + 84 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(84 + 126 + 84 + 28 + 84 + 56);
  SYNC(0x055EFE);

  object = c->a[0];
  record = c->a[1];
  object_slot_flags_write(object, (uint8_t)(object_slot_flags_read(object) | FRAME_STEPPED_BIT));
  uint8_t index = object_slot_frame_index_read(object);
  uint8_t next_index = (uint8_t)(index + 1);
  object_slot_frame_index_write(object, next_index);
  m68k_flags_add8(c, 1, index, next_index);
  c->d[0] = 0;
  CHARGE(140 + 112 + 28 + 28 + 84 + 56);
  if (next_index >= animation_record_frame_count_read(record)) {
    object_slot_frame_index_write(object, 0);
    next_index = 0;
    CHARGE(56 + 112 + 28);
  } else {
    CHARGE(70);
  }
  c->d[1] = next_index;
  object_slot_frame_write(object, rd8(record + animation_record_frames + next_index));
  object_slot_frame_timer_write(object, 0);
  m68k_flags_move8(c, 0);
  CHARGE(154 + 84 + 112);
  m68k_rts(c);
}
