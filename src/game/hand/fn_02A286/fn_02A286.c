#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PATROL_SPEED 0x0180
#define CHASE_FRAME_BIT 0x08
#define CHASE_RANGE 0x40
#define FACING_RIGHT_BIT 0x80

static uint32_t with_low_word(uint32_t reg, uint32_t value)
{
  return (reg & 0xFFFF0000u) | (value & 0xFFFFu);
}

static int keeps_right(struct cpu *c, uint32_t object, uint16_t x)
{
  uint16_t limit = patrol_object_x_max_read(object);
  m68k_flags_cmp16(c, limit, x, (uint16_t)(x - limit));
  CHARGE(84);
  if ((int16_t)x < (int16_t)limit) {
    CHARGE(70);
    return 1;
  }
  CHARGE(56 + 70);
  return 0;
}

static int keeps_left(struct cpu *c, uint32_t object, uint16_t x)
{
  uint16_t limit = patrol_object_x_min_read(object);
  m68k_flags_cmp16(c, limit, x, (uint16_t)(x - limit));
  CHARGE(84);
  if ((int16_t)x > (int16_t)limit) {
    CHARGE(70);
    return 1;
  }
  CHARGE(56 + 70);
  return 0;
}

static int patrol_heads_right(struct cpu *c, uint32_t object)
{
  uint16_t x = level_object_x_read(object);
  c->d[0] = with_low_word(c->d[0], x);
  CHARGE(84 + 112);
  if (object_slot_flags_read(object) & FACING_RIGHT_BIT) {
    CHARGE(56);
    return keeps_right(c, object, x);
  }
  CHARGE(70);
  return !keeps_left(c, object, x);
}

void hand_02A286(struct cpu *c)
{
  SYNC(0x02A286);

  uint32_t object = c->a[0];
  c->d[1] = with_low_word(c->d[1], PATROL_SPEED);
  CHARGE(56 + 112);
  int heads_right;
  if ((frame_counter_layout_low_byte_read(frame_counter) & CHASE_FRAME_BIT) == 0) {
    c->z = 1;
    CHARGE(70);
    heads_right = patrol_heads_right(c, object);
  } else {
    /* lea of an absolute short address sign-extends it, so a1 carries the high byte. */
    c->a[1] = (uint32_t)(int32_t)(int16_t)player_object;
    uint16_t x = level_object_x_read(object);
    c->d[0] = with_low_word(c->d[0], x);
    uint16_t player_x = player_object_layout_x_read(c->a[1]);
    uint16_t gap = (uint16_t)(x - player_x);
    m68k_flags_sub16(c, player_x, x, gap);
    CHARGE(56 + 56 + 84 + 28 + 84);
    if ((int16_t)x > (int16_t)player_x) {
      CHARGE(70);
    } else {
      uint16_t negated = (uint16_t)(0u - gap);
      m68k_flags_sub16(c, gap, 0, negated);
      gap = negated;
      CHARGE(56 + 28);
    }
    c->d[2] = with_low_word(c->d[2], gap);

    SYNC(0x02A2A4);
    m68k_flags_cmp16(c, CHASE_RANGE, gap, (uint16_t)(gap - CHASE_RANGE));
    CHARGE(56);
    if ((int16_t)gap > CHASE_RANGE) {
      CHARGE(70);
      heads_right = patrol_heads_right(c, object);
    } else {
      player_x = player_object_layout_x_read(c->a[1]);
      m68k_flags_cmp16(c, player_x, x, (uint16_t)(x - player_x));
      CHARGE(56 + 84);
      if ((int16_t)x < (int16_t)player_x) {
        CHARGE(70);
        heads_right = keeps_right(c, object, x);
      } else {
        CHARGE(56 + 70);
        heads_right = !keeps_left(c, object, x);
      }
    }
  }

  uint8_t flags = object_slot_flags_read(object);
  if (heads_right) {
    object_slot_velocity_x_write(object, PATROL_SPEED);
    object_slot_flags_write(object, (uint8_t)(flags | FACING_RIGHT_BIT));
    m68k_flags_move16(c, PATROL_SPEED);
    c->z = (uint8_t)((flags & FACING_RIGHT_BIT) == 0);
    CHARGE(84 + 140 + 112);
    m68k_rts(c);
    return;
  }
  uint16_t speed = (uint16_t)(0u - PATROL_SPEED);
  c->d[1] = with_low_word(c->d[1], speed);
  /* neg.w of the nonzero speed always sets X. */
  c->x = 1;
  object_slot_velocity_x_write(object, speed);
  object_slot_flags_write(object, (uint8_t)(flags & ~FACING_RIGHT_BIT));
  m68k_flags_move16(c, speed);
  c->z = (uint8_t)((flags & FACING_RIGHT_BIT) == 0);
  CHARGE(28 + 84 + 140 + 112);
  m68k_rts(c);
}
