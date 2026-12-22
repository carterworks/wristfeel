#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SCENES_PER_GROUP 3
#define CLOCKS_BEFORE_DIVIDE (28 + 84)

/* divu for a quotient that fits in 16 bits: 16 cycles of setup, then each of the
   15 quotient steps costs 4 when the remainder's top bit is set, else 8, or 6 when
   that step subtracts. */
static int divide_cycles(uint32_t dividend, uint16_t divisor)
{
  uint32_t high = (uint32_t)divisor << 16;
  uint32_t remainder = dividend;
  int cycles = 16;
  for (int step = 0; step < 15; step++) {
    if (remainder & 0x80000000u) {
      remainder = (remainder << 1) - high;
      cycles += 4;
    } else {
      remainder <<= 1;
      cycles += 8;
      if (remainder >= high) {
        remainder -= high;
        cycles -= 2;
      }
    }
  }
  return cycles;
}

void hand_05B48E(struct cpu *c)
{
  SYNC(0x05B48E);
  CHARGE(70);
  SYNC(0x05B538);

  uint32_t scene = scene_loaded_id_read();
  uint16_t group = (uint16_t)(scene / SCENES_PER_GROUP);
  c->d[0] = group | ((scene % SCENES_PER_GROUP) << 16);
  m68k_flags_move16(c, group);
  int divide = divide_cycles(scene, SCENES_PER_GROUP);
  m68k_refresh_skip(c, CLOCKS_BEFORE_DIVIDE + 7 * (int64_t)divide);
  CHARGE(CLOCKS_BEFORE_DIVIDE + 28 + 7 * divide);
  SYNC(0x05B542);

  uint16_t row_offset = (uint16_t)((uint16_t)(c->d[0] - 1) * 2);
  /* X comes from the add.w doubling group - 1, which carries only when group was 0. */
  c->x = (uint8_t)((uint16_t)c->d[0] == 0);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | row_offset;
  uint16_t velocity_y = rd16(scene_group_velocity_y_table + (uint32_t)(int32_t)(int16_t)row_offset);
  c->d[4] = velocity_y;
  m68k_flags_move16(c, velocity_y);
  CHARGE(28 + 28 + 28 + 98 + 112);
  m68k_rts(c);
}
