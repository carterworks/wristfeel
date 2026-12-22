#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ANIMATION_ENDED_BIT 0x04

void hand_005200(struct cpu *c)
{
  SYNC(0x005200);

  uint32_t player = c->a[0];
  uint16_t animation = object_slot_animation_read(player);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | animation;
  uint32_t record = c->a[1] + (uint32_t)(int16_t)rd16(c->a[1] + (uint32_t)(int16_t)animation);
  c->a[1] = record;

  if (rd8(record + animation_id_record_frame_count) == 0) {
    object_slot_frame_index_write(player, 0);
    uint16_t first_id = (uint16_t)rd16(record + animation_id_record_animation_ids);
    player_object_layout_animation_id_write(player, first_id);
    m68k_flags_move16(c, first_id);
    CHARGE(84 + 126 + 56 + 70 + 112 + 140 + 112);
    m68k_rts(c);
    return;
  }

  uint8_t timer_before = object_slot_frame_timer_read(player);
  uint8_t timer = (uint8_t)(timer_before + 1);
  m68k_flags_add8(c, 1, timer_before, timer);
  uint8_t duration = rd8(record + animation_id_record_frame_duration);
  m68k_flags_cmp8(c, duration, timer, (uint8_t)(timer - duration));
  int clocks = 0;
  clocks += 84 + 126 + 56 + 56 + 84 + 28 + 84;
  if (timer < duration) {
    c->d[0] = (c->d[0] & 0xFFFFFF00u) | timer;
    clocks += 70;
  } else {
    uint8_t index = object_slot_frame_index_read(player);
    object_slot_frame_index_write(player, (uint8_t)(index + 1));
    c->x = (uint8_t)(index == 0xFF);
    c->d[0] = 0;
    m68k_flags_move32(c, 0);
    clocks += 56 + 112 + 28;
  }
  CHARGE(clocks);

  SYNC(0x00521E);
  object_slot_frame_timer_write(player, (uint8_t)c->d[0]);
  uint8_t index = object_slot_frame_index_read(player);
  clocks = 84 + 28 + 84 + 56 + 28 + 154 + 112;
  if (index < rd8(record + animation_id_record_frame_count)) {
    clocks += 70;
  } else {
    object_slot_frame_index_write(player, 0);
    object_slot_flags_write(player,
                            (uint8_t)(object_slot_flags_read(player) | ANIMATION_ENDED_BIT));
    index = 0;
    clocks += 56 + 112 + 28 + 140;
  }
  uint32_t id_offset = (uint32_t)index * 2u;
  c->d[0] = id_offset;
  c->x = 0;
  uint16_t id = (uint16_t)rd16(record + animation_id_record_animation_ids + id_offset);
  player_object_layout_animation_id_write(player, id);
  m68k_flags_move16(c, id);
  CHARGE(clocks);
  m68k_rts(c);
}
