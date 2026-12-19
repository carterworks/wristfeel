#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STATE_STEP 4
#define LAUNCH_FRAME 4
#define LAUNCH_VELOCITY_X 0xF400
#define LAUNCH_Y_BELOW_X 0x80
#define RELEASE_FRAME 0
#define OWNER_RELEASED 0xFF

static uint32_t with_low_word(uint32_t reg, uint16_t low_word)
{
  return (reg & 0xFFFF0000u) | low_word;
}

static void launch(struct cpu *c, uint32_t object)
{
  object_slot_frame_write(object, LAUNCH_FRAME);
  object_slot_velocity_x_write(object, LAUNCH_VELOCITY_X);
  object_slot_velocity_y_write(object, (uint16_t)-LAUNCH_VELOCITY_X);
  uint16_t x = level_object_x_read(object);
  uint16_t y = (uint16_t)(x + LAUNCH_Y_BELOW_X);
  c->d[0] = with_low_word(c->d[0], y);
  level_object_y_write(object, y);
  m68k_flags_add16(c, LAUNCH_Y_BELOW_X, x, y);
  m68k_flags_move16(c, y);
  CHARGE(112 + 56 + 84 + 28 + 84 + 84 + 56 + 84 + 112);
}

void hand_0106F0(struct cpu *c)
{
  SYNC(0x0106F0);

  uint32_t object = c->a[0];
  uint8_t state = level_object_state_read(object);
  uint8_t next_state = (uint8_t)(state + STATE_STEP);
  level_object_state_write(object, next_state);
  m68k_flags_add8(c, STATE_STEP, state, next_state);
  uint32_t owner = (uint32_t)(int32_t)(int16_t)routine_668_object_owner_read(object);
  c->a[1] = owner;
  uint8_t owner_substate = level_object_substate_read(owner);
  m68k_flags_move8(c, owner_substate);
  CHARGE(70 + 112 + 84 + 84);
  if (owner_substate != 0) {
    CHARGE(70);
    launch(c, object);
    m68k_rts(c);
    return;
  }
  CHARGE(56);

  SYNC(0x0107F8);

  uint8_t chance = random_value_layout_low_byte_read(random_value);
  if ((int8_t)chance >= 0) {
    CHARGE(84 + 56);
    launch(c, object);
    m68k_rts(c);
    return;
  }
  object_slot_frame_write(object, RELEASE_FRAME);
  uint16_t velocity = object_slot_velocity_x_read(object);
  uint16_t halved = (uint16_t)((int16_t)velocity >> 1);
  c->d[0] = with_low_word(c->d[0], halved);
  object_slot_velocity_x_write(object, halved);
  level_object_substate_write(owner, OWNER_RELEASED);
  /* X keeps the bit the asr.w shifted out: the moves after it leave X alone. */
  c->x = (uint8_t)(velocity & 1u);
  m68k_flags_move8(c, OWNER_RELEASED);
  CHARGE(84 + 70 + 112 + 84 + 56 + 84 + 112 + 112);
  m68k_rts(c);
}
