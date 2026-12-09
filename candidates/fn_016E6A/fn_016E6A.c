#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PAD1_HELD pad1_state
#define PAD1_PRESSED (pad1_state + 1)
#define PAD_LEFT_RIGHT 0x0C
#define PAD_ABC 0x70

#define PLAYER_ATTACHED_BIT 0x04
#define PLAYER_ANIMATION_END 0x3C
#define PENDING_BIT 0x80
#define IDLE_TIMER_DONE 0x80
#define HELD_TIMER_DONE 0x10

#define ATTACH_FREE 0
#define ATTACH_RELEASE_HELD 1
#define ATTACH_THROW 3
#define ATTACH_THROWN 4
#define ATTACH_RELEASE_THROWN 5

#define STATE_HOLD 0x090B
#define STATE_THROW 0x090C

static uint32_t with_low_byte(uint32_t reg, uint32_t value)
{
  return (reg & 0xFFFFFF00u) | (value & 0xFFu);
}

/* d0.b and the flags must end as the original's last test left them, because
   the caller can observe both; the return value is that path's clocks. */
static int player_input_or_motion(struct cpu *c, int *active)
{
  uint32_t left_right = rd8(PAD1_HELD) & PAD_LEFT_RIGHT;
  c->d[0] = with_low_byte(c->d[0], left_right);
  m68k_flags_logic8(c, left_right);
  *active = left_right != 0;
  if (*active) return 84 + 56 + 70;

  uint32_t abc = rd8(PAD1_PRESSED) & PAD_ABC;
  c->d[0] = with_low_byte(c->d[0], abc);
  m68k_flags_logic8(c, abc);
  *active = abc != 0;
  if (*active) return 2 * (84 + 56) + 56 + 70;

  uint32_t velocity = rd32(c->a[0] + object_slot_velocity_x);
  m68k_flags_logic32(c, velocity);
  *active = velocity != 0;
  return 2 * (84 + 56 + 56) + 112 + (*active ? 70 : 56);
}

static void clear_idle_timer_and_action(struct cpu *c)
{
  wr16(c->a[0] + player_object_layout_idle_timer, 0);
  wr8(c->a[0] + player_object_layout_idle_action, 0);
  m68k_flags_move8(c, 0);
}

static void increment_idle_timer(struct cpu *c)
{
  uint32_t timer = rd8(c->a[0] + player_object_layout_idle_timer);
  uint32_t next = (timer + 1) & 0xFFu;
  wr8(c->a[0] + player_object_layout_idle_timer, next);
  m68k_flags_add8(c, 1, timer, next);
}

static int test_and_set_action_pending(struct cpu *c)
{
  uint32_t action = rd8(c->a[0] + player_object_layout_idle_action);
  wr8(c->a[0] + player_object_layout_idle_action, action | PENDING_BIT);
  c->z = (action & PENDING_BIT) == 0;
  return !c->z;
}

static void reset_animation_and_detach(struct cpu *c)
{
  wr8(c->a[0] + object_slot_frame_timer, 0);
  wr8(c->a[0] + object_slot_frame_index, 0);
  wr16(c->a[0] + object_slot_animation, 0);
  wr16(c->a[0] + PLAYER_ANIMATION_END, 0);
  m68k_flags_move8(c, 0);
  uint32_t flags = rd8(c->a[0] + object_slot_flags);
  wr8(c->a[0] + object_slot_flags, flags & ~PLAYER_ATTACHED_BIT);
  c->z = (flags & PLAYER_ATTACHED_BIT) == 0;
}

void hand_016E6A(struct cpu *c)
{
  SYNC(0x016E6A);
  int active = 0;

  uint32_t attach = object_attach_state_read();
  m68k_flags_logic8(c, attach);
  if (attach == ATTACH_FREE) {
    CHARGE(112 + 84 + player_input_or_motion(c, &active));
    if (active) {
      SYNC(0x016E9E);
      clear_idle_timer_and_action(c);
      CHARGE(112 + 112 + 112);
      m68k_rts(c);
      return;
    }

    SYNC(0x016E8E);
    uint32_t timer = rd8(c->a[0] + player_object_layout_idle_timer);
    c->z = (timer & IDLE_TIMER_DONE) == 0;
    if (!(timer & IDLE_TIMER_DONE)) {
      increment_idle_timer(c);
      CHARGE(112 + 84 + 112 + 112);
      m68k_rts(c);
      return;
    }
    CHARGE(112 + 70 + 140);
    if (test_and_set_action_pending(c)) {
      CHARGE(70 + 112);
      m68k_rts(c);
      return;
    }
    CHARGE(56);

    SYNC(0x016EB4);
    reset_animation_and_detach(c);
    uint32_t level = rd8(level_data_index);
    uint32_t idle_action = (level + 5) & 0xFFu;
    m68k_flags_add8(c, 5, level, idle_action);
    c->d[0] = with_low_byte(c->d[0], idle_action);
    uint32_t action = rd8(c->a[0] + player_object_layout_idle_action) | idle_action;
    wr8(c->a[0] + player_object_layout_idle_action, action);
    m68k_flags_logic8(c, action);
    CHARGE(4 * 112 + 140 + 84 + 28 + 112 + 112);
    m68k_rts(c);
    return;
  }

  CHARGE(112 + 70);
  SYNC(0x016ED6);
  attach = object_attach_state_read();
  if (attach == ATTACH_RELEASE_HELD || attach == ATTACH_RELEASE_THROWN) {
    uint16_t state = attach == ATTACH_RELEASE_HELD ? STATE_HOLD : STATE_THROW;
    wr16(c->a[0] + object_slot_state, state);
    m68k_flags_move16(c, state);
    CHARGE(140 + (attach == ATTACH_RELEASE_HELD ? 0 : 84 + 140) + 70 + 112 + 112);
    m68k_rts(c);
    return;
  }

  CHARGE(2 * (140 + 84) + player_input_or_motion(c, &active));
  if (!active) {
    SYNC(0x016F08);
    uint32_t state = object_attach_state_read();
    object_attach_state_write(state & ~PENDING_BIT);
    c->z = (state & PENDING_BIT) == 0;
    active = (state & PENDING_BIT) != 0;
    CHARGE(168 + (active ? 70 : 56));
    if (!active) {
      uint32_t timer = rd8(c->a[0] + player_object_layout_idle_timer);
      c->z = (timer & HELD_TIMER_DONE) == 0;
      if (!(timer & HELD_TIMER_DONE)) {
        increment_idle_timer(c);
        CHARGE(112 + 84 + 112 + 112);
        m68k_rts(c);
        return;
      }
      CHARGE(112 + 70);

      SYNC(0x016F42);
      if (test_and_set_action_pending(c)) {
        CHARGE(140 + 70 + 112);
        m68k_rts(c);
        return;
      }
      reset_animation_and_detach(c);
      uint32_t action = rd8(c->a[0] + player_object_layout_idle_action);
      uint32_t held_action = (action + 3) & 0xFFu;
      wr8(c->a[0] + player_object_layout_idle_action, held_action);
      m68k_flags_add8(c, 3, action, held_action);
      CHARGE(140 + 56 + 4 * 112 + 140 + 112 + 112);
      m68k_rts(c);
      return;
    }
  }

  SYNC(0x016F22);
  clear_idle_timer_and_action(c);
  attach = object_attach_state_read();
  if (attach == ATTACH_THROW) {
    object_attach_state_write(ATTACH_THROWN);
    m68k_flags_move8(c, ATTACH_THROWN);
    CHARGE(112 + 112 + 140 + 56 + 140 + 112);
  } else {
    m68k_flags_cmp8(c, ATTACH_THROW, attach, (attach - ATTACH_THROW) & 0xFFu);
    CHARGE(112 + 112 + 140 + 70 + 112);
  }
  m68k_rts(c);
}
