#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

enum edge { NO_EDGE, LOW_EDGE, HIGH_EDGE };

static uint16_t low_bound(uint32_t self, int vertical)
{
  return vertical ? layout_region_object_top_y_read(self) : layout_region_object_left_x_read(self);
}

static uint16_t high_bound(uint32_t self, int vertical)
{
  return vertical ? layout_region_object_bottom_y_read(self)
                  : layout_region_object_right_x_read(self);
}

static enum edge edge_reached(struct cpu *c, uint32_t self, int vertical, uint16_t position,
                              uint16_t velocity)
{
  c->d[0] = (c->d[0] & 0xFFFF0000u) | position;
  m68k_flags_logic16(c, velocity);
  if (velocity == 0) {
    CHARGE(84 + 84 + 70);
    return NO_EDGE;
  }
  if ((int16_t)velocity > 0) {
    uint16_t high = high_bound(self, vertical);
    m68k_flags_cmp16(c, high, position, (uint16_t)(position - high));
    if ((int16_t)position < (int16_t)high) {
      CHARGE(84 + 84 + 56 + 84 + 56 + 70);
      return NO_EDGE;
    }
    CHARGE(84 + 84 + 56 + 84 + 56 + 56 + 112 + 140 + 70);
    return HIGH_EDGE;
  }
  uint16_t low = low_bound(self, vertical);
  m68k_flags_cmp16(c, low, position, (uint16_t)(position - low));
  if ((int16_t)position > (int16_t)low) {
    CHARGE(84 + 84 + 56 + 84 + 70 + 70);
    return NO_EDGE;
  }
  CHARGE(84 + 84 + 56 + 84 + 70 + 56 + 112 + 140);
  return LOW_EDGE;
}

static uint16_t edge_position(struct cpu *c, uint32_t self, int vertical, enum edge reached)
{
  uint16_t edge = reached == HIGH_EDGE ? high_bound(self, vertical) : low_bound(self, vertical);
  m68k_flags_move16(c, edge);
  return edge;
}

void hand_029D8C(struct cpu *c)
{
  SYNC(0x029D8C);
  uint32_t self = c->a[0];
  uint16_t x = level_object_x_read(self);
  enum edge reached = edge_reached(c, self, 0, x, object_slot_velocity_x_read(self));
  if (reached != NO_EDGE) {
    object_slot_velocity_x_write(self, 0);
    level_object_x_write(self, edge_position(c, self, 0, reached));
  }
  SYNC(0x029DC0);

  self = c->a[0];
  uint16_t y = level_object_y_read(self);
  reached = edge_reached(c, self, 1, y, object_slot_velocity_y_read(self));
  if (reached != NO_EDGE) {
    object_slot_velocity_y_write(self, 0);
    level_object_y_write(self, edge_position(c, self, 1, reached));
  }
  CHARGE(112);
  m68k_rts(c);
}
