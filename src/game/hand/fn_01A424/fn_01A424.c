#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SLOW_VERTICAL_BIT 0x02
#define SLOW_STEP 0x28

static int step_toward_zero(struct cpu *c, uint32_t address, uint16_t velocity)
{
  if ((int16_t)velocity < 0) {
    uint16_t stepped = (uint16_t)(velocity + SLOW_STEP);
    m68k_flags_add16(c, SLOW_STEP, velocity, stepped);
    wr16(address, stepped);
    CHARGE(56 + 140);
    if ((int16_t)stepped < 0) {
      CHARGE(70);
      return 0;
    }
    wr16(address, 0);
    CHARGE(56 + 112 + 70);
    return 1;
  }
  uint16_t stepped = (uint16_t)(velocity - SLOW_STEP);
  m68k_flags_sub16(c, SLOW_STEP, velocity, stepped);
  wr16(address, stepped);
  CHARGE(70 + 140);
  if ((int16_t)stepped >= 0) {
    CHARGE(70);
    return 0;
  }
  wr16(address, 0);
  CHARGE(56 + 112);
  return 1;
}

void hand_01A424(struct cpu *c)
{
  SYNC(0x01A424);

  uint32_t player = c->a[0];
  int vertical = (player_object_layout_slow_axis_flags_read(player) & SLOW_VERTICAL_BIT) != 0;
  uint32_t address = player + (vertical ? object_slot_velocity_y : object_slot_velocity_x);
  CHARGE(112 + 84);
  if (vertical)
    CHARGE(70);
  else
    CHARGE(56);
  uint16_t velocity = (uint16_t)rd16(address);
  m68k_flags_move16(c, velocity);
  if (velocity == 0) {
    CHARGE(70);
  } else {
    CHARGE(56);
    int cleared = step_toward_zero(c, address, velocity);
    if (cleared) {
      m68k_flags_move16(c, 0);
    }
    if (cleared && vertical && (int16_t)velocity > 0) {
      CHARGE(112);
      m68k_rts(c);
      return;
    }
  }
  CHARGE(112);
  m68k_rts(c);
}
