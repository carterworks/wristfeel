#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FIRST_ZONE_START 0x11CC
#define FIRST_ZONE_END 0x1296
#define SECOND_ZONE_START 0x133C
#define SECOND_ZONE_END 0x140A
#define THIRD_ZONE_START 0x14CC
#define THIRD_ZONE_LAST 0x1680

static int camera_below(struct cpu *c, uint16_t camera, uint16_t limit, int *clocks)
{
  m68k_flags_cmp16(c, limit, camera, (uint16_t)(camera - limit));
  int below = (int16_t)camera < (int16_t)limit;
  *clocks += 56 + (below ? 70 : 56);
  return below;
}

static int camera_in_zone(struct cpu *c, uint16_t camera, int *clocks)
{
  if (camera_below(c, camera, FIRST_ZONE_START, clocks)) return 0;
  if (camera_below(c, camera, FIRST_ZONE_END, clocks)) return 1;
  if (camera_below(c, camera, SECOND_ZONE_START, clocks)) return 0;
  if (camera_below(c, camera, SECOND_ZONE_END, clocks)) return 1;
  if (camera_below(c, camera, THIRD_ZONE_START, clocks)) return 0;
  m68k_flags_cmp16(c, THIRD_ZONE_LAST, camera, (uint16_t)(camera - THIRD_ZONE_LAST));
  int inside = (int16_t)camera <= THIRD_ZONE_LAST;
  *clocks += 56 + (inside ? 56 : 70);
  return inside;
}

void hand_023D3A(struct cpu *c)
{
  SYNC(0x023D3A);

  uint16_t camera = (uint16_t)rd16(camera_x);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | camera;

  int clocks = 84;
  int inside = camera_in_zone(c, camera, &clocks);
  uint32_t table = inside ? camera_zone_inside_state_table : camera_zone_outside_state_table;
  uint8_t state = rd8(table + (uint32_t)(int32_t)(int16_t)c->d[0]);
  level_object_state_write(c->a[0], state);
  m68k_flags_move8(c, state);
  CHARGE(clocks + 154 + 112);
  m68k_rts(c);
}
