#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ANIMATION_ENDED_BIT 0x04

void hand_0051C2(struct cpu *c)
{
  SYNC(0x0051C2);

  uint32_t object = c->a[0];
  uint16_t animation = object_slot_animation_read(object);
  uint32_t record = c->a[1] + (uint32_t)(int16_t)rd16(c->a[1] + (uint32_t)(int16_t)animation);
  c->a[1] = record;

  uint8_t timer = (uint8_t)(object_slot_frame_timer_read(object) + 1);
  /* X is the carry out of addq.b; it is 0 unless the timer wrapped from 0xFF. */
  c->x = timer == 0;
  uint8_t duration = rd8(record + animation_record_frame_duration);
  CHARGE(84 + 126 + 84 + 28 + 84);
  if (timer < duration) {
    m68k_flags_cmp8(c, duration, timer, (uint8_t)(timer - duration));
    c->d[0] = (c->d[0] & 0xFFFF0000u) | (animation & 0xFF00u) | timer;
    CHARGE(70);
  } else {
    uint8_t index = object_slot_frame_index_read(object);
    object_slot_frame_index_write(object, (uint8_t)(index + 1));
    c->x = index == 0xFF;
    c->d[0] = 0;
    m68k_flags_move32(c, 0);
    CHARGE(56 + 112 + 28);
  }

  SYNC(0x0051DC);
  object_slot_frame_timer_write(object, (uint8_t)c->d[0]);
  uint8_t index = object_slot_frame_index_read(object);
  c->d[0] = index;
  uint8_t frame_count = rd8(record + animation_record_frame_count);
  if (index < frame_count) {
    uint8_t frame = rd8(record + animation_record_frames + index);
    object_slot_frame_write(object, frame);
    m68k_flags_move8(c, frame);
    CHARGE(84 + 28 + 84 + 56 + 70 + 154 + 112);
    m68k_rts(c);
    return;
  }

  object_slot_frame_index_write(object, 0);
  c->d[0] = 0;
  uint8_t flags = object_slot_flags_read(object);
  object_slot_flags_write(object, flags | ANIMATION_ENDED_BIT);
  m68k_flags_move32(c, 0);
  c->z = (uint8_t)((flags & ANIMATION_ENDED_BIT) == 0);
  CHARGE(84 + 28 + 84 + 56 + 56 + 112 + 28 + 140 + 112);
  m68k_rts(c);
}
