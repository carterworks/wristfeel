#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NO_RESPAWN_BIT 0x80
#define RESPAWN_READY 0x0001
#define RESPAWN_PENDING 0x0101
#define NEVER_RESPAWN 0xFFFF

static uint16_t absolute_distance(struct cpu *c, uint16_t position, uint16_t centre, int *clocks)
{
  uint16_t distance = (uint16_t)(position - centre);
  m68k_flags_sub16(c, centre, position, distance);
  if ((int16_t)distance < 0) {
    uint16_t negated = (uint16_t)-distance;
    m68k_flags_sub16(c, distance, 0, negated);
    *clocks += 56 + 28;
    return negated;
  }
  *clocks += 70;
  return distance;
}

void hand_0057BA(struct cpu *c)
{
  SYNC(0x0057BA);
  uint32_t record = c->a[4];
  c->d[0] = (c->d[0] & 0xFFFF0000u) | level_stream_entry_spawn_state_read(c->a[3]);
  uint16_t reach_x = level_stream_record_reach_x_read(record);
  int clocks = 0;
  clocks += 56 + 84 + 28;
  uint16_t distance_x = absolute_distance(c, (uint16_t)c->d[4], (uint16_t)c->d[1], &clocks);
  c->d[4] = (c->d[4] & 0xFFFF0000u) | distance_x;
  c->d[6] = (c->d[6] & 0xFFFF0000u) | reach_x;
  m68k_flags_cmp16(c, reach_x, distance_x, (uint16_t)(distance_x - reach_x));
  clocks += 28;
  int out_of_reach = (int16_t)distance_x > (int16_t)reach_x;
  if (out_of_reach) {
    clocks += 70;
  } else {
    clocks += 56 + 84 + 84 + 28;
    uint16_t reach_y = level_stream_record_reach_y_read(record);
    uint16_t distance_y =
        absolute_distance(c, level_stream_record_y_read(record), (uint16_t)c->d[2], &clocks);
    c->d[5] = (c->d[5] & 0xFFFF0000u) | distance_y;
    c->d[6] = (c->d[6] & 0xFFFF0000u) | reach_y;
    m68k_flags_cmp16(c, reach_y, distance_y, (uint16_t)(distance_y - reach_y));
    clocks += 28;
    out_of_reach = (int16_t)distance_y > (int16_t)reach_y;
    clocks += out_of_reach ? 56 : 70;
  }

  if (out_of_reach) {
    CHARGE(clocks);
    SYNC(0x0057DC);
    uint16_t spawn_state = (uint16_t)c->d[0];
    m68k_flags_logic16(c, spawn_state);
    clocks = 28;
    if (spawn_state == 0) {
      uint8_t flags = level_stream_record_flags_read(c->a[4]);
      m68k_flags_logic8(c, flags);
      clocks += 70 + 84;
      if (!(flags & NO_RESPAWN_BIT)) {
        level_stream_entry_spawn_state_write(c->a[3], RESPAWN_READY);
        m68k_flags_move16(c, RESPAWN_READY);
        clocks += 56 + 84 + 112;
        CHARGE(clocks);
        m68k_rts(c);
        return;
      }
      clocks += 70;
    } else if ((int16_t)spawn_state > 0) {
      clocks += 56 + 70;
    } else {
      m68k_flags_cmp16(c, NEVER_RESPAWN, spawn_state, (uint16_t)(spawn_state - NEVER_RESPAWN));
      clocks += 56 + 84 + 70 + 56;
      if (spawn_state != NEVER_RESPAWN) {
        level_stream_entry_spawn_state_write(c->a[3], RESPAWN_PENDING);
        m68k_flags_move16(c, RESPAWN_PENDING);
        clocks += 56 + 84 + 112;
        CHARGE(clocks);
        m68k_rts(c);
        return;
      }
      clocks += 70;
    }
  }
  CHARGE(clocks);
  SYNC(0x0057E8);
  CHARGE(112);
  m68k_rts(c);
}
