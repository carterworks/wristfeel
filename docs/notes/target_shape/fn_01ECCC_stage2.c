#include "names.h"
#include "stage2.h"

#define STATE_GRABBING 0x80
#define FLAGS_SUSPENDED 0x02
#define STATUS_CARRIED 0x02
#define FACING_TURNING 0x02
#define GRAB_POSE 0x2A
#define SOUND_GRAB 0x2C

#define grab_link_slot (level_object_slots + 0x000)
#define grab_hand_slot (level_object_slots + 0x100)

static void clear_bits8(uint32_t address, uint8_t bits)
{
  wr8(address, rd8(address) & (uint8_t)~bits);
}

static void set_bits8(uint32_t address, uint8_t bits)
{
  wr8(address, rd8(address) | bits);
}

void player_grab_begin(object_slot player)
{
  uint8_t state = rd8(player + object_slot_state);
  wr8(player + object_slot_state, state | STATE_GRABBING);
  if (state & STATE_GRABBING) {
    player_grab_steer(player);
    return;
  }

  wr8(player + 0x35, 2);
  wr8(player + 0x58, 0);
  if (rd16(player + 0x36) != 0) {
    clear_bits8(player + object_slot_flags, FLAGS_SUSPENDED);
    wr16(player + 0x36, 0);
  }
  wr16(player + object_slot_velocity_x, 0);
  wr16(player + object_slot_velocity_y, 0);
  wr8(player + 0x4E, 0);
  wr8(player + 0x2F, GRAB_POSE);
  clear_bits8(player + object_slot_terrain_offset, 0x02);
  clear_bits8(grab_link_slot + object_slot_terrain_offset, 0x02);
  set_bits8(grab_hand_slot + object_slot_flags, FLAGS_SUSPENDED);
  set_bits8(grab_hand_slot + 0x42, 0x02);

  uint8_t status = rd8(player + object_slot_status);
  wr8(player + object_slot_status, status & (uint8_t)~STATUS_CARRIED);
  if ((status & STATUS_CARRIED) && object_slot_previous_read(player) != 0) {
    object_slot carrier = (uint32_t)(int32_t)(int16_t)object_slot_previous_read(player);
    clear_bits8(carrier + object_slot_status, STATUS_CARRIED);
  }
  clear_bits8(player + object_slot_facing, FACING_TURNING);

  wr8(player_grab_step, (uint8_t)object_step_against_motion(player));
  wr8(player + 0x18, 0);
  wr16(player + 0x3C, 0);
  sound_command_push(SOUND_GRAB);

  player_grab_start_ramp(player);
  player_grab_steer(player);
}
