#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define WRAP_CHILDREN 0x01u
#define HIDDEN 0x02u
#define WRAP_LEFT_LIMIT -0x28
#define WRAP_RIGHT_LIMIT 0x168
#define WRAP_SPAN 0x190
#define HIDE_LEFT_LIMIT -0x20
#define HIDE_RIGHT_LIMIT 0x160

void hand_05DBC2(struct cpu *c)
{
  SYNC(0x05DBC2);

  uint32_t object = c->a[0];
  uint32_t parent = (uint32_t)(int32_t)(int16_t)object_slot_sprite_record_read(object);
  c->a[2] = parent;
  uint8_t mode = rd8(parent + level_object_slot_46_object_child_mode_bits);
  CHARGE(84 + 112);

  if (mode & WRAP_CHILDREN) {
    object_slot_flags_write(object, (uint8_t)(object_slot_flags_read(object) & ~HIDDEN));
    int16_t x = (int16_t)level_object_x_read(object);
    CHARGE(84 + 140 + 84 + 56);
    if (x > WRAP_LEFT_LIMIT) {
      CHARGE(70);
    } else {
      int16_t wrapped = (int16_t)(x + WRAP_SPAN);
      c->x = (uint8_t)(((uint32_t)(uint16_t)x + WRAP_SPAN) >> 16);
      x = wrapped;
      CHARGE(56 + 56);
    }
    CHARGE(56);
    if (x < WRAP_RIGHT_LIMIT) {
      CHARGE(70);
    } else {
      c->x = (uint8_t)((uint16_t)x < WRAP_SPAN);
      x = (int16_t)(x - WRAP_SPAN);
      CHARGE(56 + 56);
    }
    c->d[1] = (c->d[1] & 0xFFFF0000u) | (uint16_t)x;
    level_object_x_write(object, (uint16_t)x);
    m68k_flags_move16(c, (uint16_t)x);
    CHARGE(84 + 112);
    m68k_rts(c);
    return;
  }

  c->z = 1;
  CHARGE(70);
  SYNC(0x05DBF4);
  uint8_t flags = object_slot_flags_read(object) & ~HIDDEN;
  object_slot_flags_write(object, flags);
  uint16_t x = level_object_x_read(object);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | x;
  CHARGE(140 + 84 + 56);
  int hide_left = (int16_t)x <= HIDE_LEFT_LIMIT;
  if (hide_left) {
    CHARGE(56 + 140);
  } else {
    CHARGE(70);
  }
  CHARGE(56);
  int hide_right = (int16_t)x >= HIDE_RIGHT_LIMIT;
  if (hide_right) {
    CHARGE(56 + 140);
  } else {
    CHARGE(70);
  }
  if (hide_left || hide_right) {
    object_slot_flags_write(object, (uint8_t)(flags | HIDDEN));
  }
  m68k_flags_cmp16(c, HIDE_RIGHT_LIMIT, x, (uint16_t)(x - HIDE_RIGHT_LIMIT));
  if (hide_right) {
    /* Z is the bit test of the last bset, which sees the bit the first bset may have set. */
    c->z = (uint8_t)!hide_left;
  }
  CHARGE(112);
  m68k_rts(c);
}
