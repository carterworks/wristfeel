#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define BLINK_START 0x64
#define SPRITE_HIDDEN 0x02u
#define BLINK_SHOW_BIT 0x04u
#define COUNTDOWN_STATUS_BIT 0x01u
#define TERRAIN_NONE 0u
#define TERRAIN_COUNTDOWN 3u
#define TERRAIN_HELD 5u

static uint32_t sub8_with_flags(struct cpu *c, uint32_t address)
{
  uint8_t old = rd8(address);
  uint8_t counted = (uint8_t)(old - 1);
  wr8(address, counted);
  m68k_flags_sub8(c, 1, old, counted);
  /* subq sets X like C */
  c->x = c->c;
  return counted;
}

static void clear_terrain_if(struct cpu *c, uint32_t player, uint8_t terrain_to_clear)
{
  uint8_t status = rotating_object_status_bits_read(player);
  rotating_object_status_bits_write(player, (uint8_t)(status & ~COUNTDOWN_STATUS_BIT));
  uint8_t terrain = player_object_layout_terrain_read(player);
  if (terrain != terrain_to_clear) {
    m68k_flags_cmp8(c, terrain_to_clear, terrain, (uint8_t)(terrain - terrain_to_clear));
    CHARGE(140 + 112 + 70);
    return;
  }
  player_object_layout_terrain_write(player, TERRAIN_NONE);
  m68k_flags_move8(c, TERRAIN_NONE);
  CHARGE(140 + 112 + 56 + 112);
}

static void clear_countdown_terrain(struct cpu *c, uint32_t player)
{
  uint8_t status = rotating_object_status_bits_read(player);
  rotating_object_status_bits_write(player, (uint8_t)(status & ~COUNTDOWN_STATUS_BIT));
  uint8_t terrain = player_object_layout_terrain_read(player);
  if (terrain != TERRAIN_COUNTDOWN) {
    m68k_flags_cmp8(c, TERRAIN_COUNTDOWN, terrain, (uint8_t)(terrain - TERRAIN_COUNTDOWN));
    CHARGE(140 + 112 + 70);
    return;
  }
  uint8_t cleared = ((player >> 12) & 1u) ? TERRAIN_NONE : TERRAIN_HELD;
  player_object_layout_terrain_write(player, cleared);
  m68k_flags_move8(c, TERRAIN_NONE);
  CHARGE(140 + 112 + 56 + 112);
}

static void count_down_terrain_hold(struct cpu *c, uint32_t player)
{
  if (sub8_with_flags(c, player + player_object_layout_terrain_hold_frames) == 0) {
    CHARGE(112 + 70);
    clear_terrain_if(c, player, TERRAIN_HELD);
    return;
  }
  uint8_t terrain = player_object_layout_terrain_read(player);
  if (terrain != TERRAIN_NONE) {
    m68k_flags_logic8(c, terrain);
    CHARGE(112 + 56 + 84 + 70);
    return;
  }
  player_object_layout_terrain_write(player, TERRAIN_HELD);
  m68k_flags_move8(c, TERRAIN_HELD);
  CHARGE(112 + 56 + 84 + 56 + 112);
}

void hand_0156E6(struct cpu *c)
{
  SYNC(0x0156E6);
  uint32_t player = c->a[0];
  uint8_t countdown = player_object_layout_countdown_read(player);
  if (countdown == 0) {
    CHARGE(84 + 70 + 112);
    count_down_terrain_hold(c, player);
    m68k_rts(c);
    return;
  }
  m68k_flags_logic8(c, countdown);
  CHARGE(84 + 56);
  SYNC(0x0156EC);

  player = c->a[0];
  countdown = (uint8_t)sub8_with_flags(c, player + player_object_layout_countdown);
  if (countdown == 0) {
    uint8_t flags = object_slot_flags_read(player);
    object_slot_flags_write(player, (uint8_t)(flags & ~SPRITE_HIDDEN));
    uint8_t hold = player_object_layout_terrain_hold_frames_read(player);
    if (hold == 0) {
      CHARGE(112 + 70 + 140 + 84 + 70 + 112);
      clear_countdown_terrain(c, player);
      m68k_rts(c);
      return;
    }
    m68k_flags_logic8(c, hold);
    CHARGE(112 + 70 + 140 + 84 + 56);
    SYNC(0x01573A);

    player = c->a[0];
    player_object_layout_terrain_write(player, TERRAIN_HELD);
    CHARGE(112 + 70 + 112);
    count_down_terrain_hold(c, player);
    m68k_rts(c);
    return;
  }
  m68k_flags_cmp8(c, BLINK_START, countdown, (uint8_t)(countdown - BLINK_START));
  CHARGE(112 + 56 + 112);
  if ((int8_t)countdown > BLINK_START) {
    CHARGE(70);
  } else {
    uint8_t flags = object_slot_flags_read(player);
    object_slot_flags_write(player, (uint8_t)(flags | SPRITE_HIDDEN));
    CHARGE(56 + 140 + 112);
    if (player_object_layout_blink_counter_read(player) & BLINK_SHOW_BIT) {
      object_slot_flags_write(player, (uint8_t)(flags & ~SPRITE_HIDDEN));
      c->z = 0;
      CHARGE(56 + 140);
    } else {
      c->z = 1;
      CHARGE(70);
    }
  }
  SYNC(0x01570E);

  player = c->a[0];
  uint8_t terrain = player_object_layout_terrain_read(player);
  if (terrain == TERRAIN_NONE) {
    player_object_layout_terrain_write(player, TERRAIN_COUNTDOWN);
    CHARGE(84 + 70 + 112);
  } else if (terrain != TERRAIN_HELD) {
    CHARGE(84 + 56 + 112 + 70);
  } else {
    player_object_layout_terrain_write(player, TERRAIN_COUNTDOWN);
    CHARGE(84 + 56 + 112 + 56 + 112);
  }
  if (player_object_layout_terrain_hold_frames_read(player) == 0) {
    m68k_flags_logic8(c, 0);
    CHARGE(84 + 70);
  } else {
    sub8_with_flags(c, player + player_object_layout_terrain_hold_frames);
    CHARGE(84 + 56 + 112);
  }
  CHARGE(112);
  m68k_rts(c);
}
