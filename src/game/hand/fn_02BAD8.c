#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ANIMATION_ENDED_BIT 0x04
#define KEPT_FLAG_BITS 0x3F
#define MIRROR_BIT 0x80
#define VERTICAL_FLIP_BIT 0x40

void hand_02BAD8(struct cpu *c)
{
  SYNC(0x02BAD8);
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
  CHARGE(84 + 126 + 84 + 28 + 84);
  if (counted < duration) {
    CHARGE(70);
  } else {
    uint8_t index = object_slot_frame_index_read(object);
    uint8_t next_index = (uint8_t)(index + 1);
    object_slot_frame_index_write(object, next_index);
    m68k_flags_add8(c, 1, index, next_index);
    c->d[0] = 0;
    m68k_flags_move32(c, 0);
    CHARGE(56 + 112 + 28);
  }

  SYNC(0x02BAF2);
  object_slot_frame_timer_write(object, (uint8_t)c->d[0]);
  uint8_t frame_index = object_slot_frame_index_read(object);
  c->d[0] = frame_index;
  uint8_t frame_count = animation_record_frame_count_read(c->a[1]);
  m68k_flags_cmp8(c, frame_count, frame_index, (uint8_t)(frame_index - frame_count));
  CHARGE(84 + 28 + 84 + 56);
  if (frame_index >= frame_count) {
    object_slot_frame_index_write(object, 0);
    c->d[0] = 0;
    uint8_t flags = object_slot_flags_read(object);
    m68k_flags_move32(c, 0);
    c->z = (uint8_t)((flags & ANIMATION_ENDED_BIT) == 0);
    object_slot_flags_write(object, (uint8_t)(flags | ANIMATION_ENDED_BIT));
    CHARGE(56 + 112 + 28 + 140 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(70);

  SYNC(0x02BB0E);
  uint32_t frame_entry = c->a[1] + animation_record_frames + (uint32_t)(int32_t)(int16_t)c->d[0];
  uint8_t frame = rd8(frame_entry);
  object_slot_flags_write(object, (uint8_t)(object_slot_flags_read(object) & KEPT_FLAG_BITS));
  uint8_t base_flip = flipped_animation_object_base_flip_read(object);
  c->d[1] = (c->d[1] & 0xFFFFFF00u) | base_flip;
  uint8_t oriented = (uint8_t)(object_slot_flags_read(object) | base_flip);
  object_slot_flags_write(object, oriented);
  m68k_flags_logic8(c, oriented);
  c->z = (uint8_t)((frame & MIRROR_BIT) == 0);
  c->d[0] = (c->d[0] & 0xFFFFFF00u) | (uint8_t)(frame & ~MIRROR_BIT);
  CHARGE(98 + 140 + 84 + 112 + 84);
  if (frame & MIRROR_BIT) {
    CHARGE(56);
    SYNC(0x02BB26);
    uint8_t flags = object_slot_flags_read(object);
    object_slot_flags_write(object, (uint8_t)(flags ^ MIRROR_BIT));
    CHARGE(140);
  } else {
    CHARGE(70);
  }
  uint8_t flipped_frame = (uint8_t)c->d[0];
  c->d[0] = (c->d[0] & 0xFFFFFF00u) | (uint8_t)(flipped_frame & ~VERTICAL_FLIP_BIT);
  CHARGE(84);
  if (flipped_frame & VERTICAL_FLIP_BIT) {
    uint8_t flags = object_slot_flags_read(object);
    object_slot_flags_write(object, (uint8_t)(flags ^ VERTICAL_FLIP_BIT));
    CHARGE(56 + 140);
  } else {
    CHARGE(70);
  }
  uint8_t shown_frame = (uint8_t)c->d[0];
  object_slot_frame_write(object, shown_frame);
  m68k_flags_move8(c, shown_frame);
  CHARGE(84 + 112);
  m68k_rts(c);
}
