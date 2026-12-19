#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define VIEW_MARGIN 0x20
#define VIEW_SPAN 0x160
#define OFF_SCREEN 1
#define ON_SCREEN 0

static uint16_t view_near_edge(struct cpu *c, uint16_t camera)
{
  uint16_t edge = (uint16_t)(camera - VIEW_MARGIN);
  m68k_flags_sub16(c, VIEW_MARGIN, camera, edge);
  return edge;
}

static uint16_t view_far_edge(struct cpu *c, uint16_t near_edge)
{
  uint16_t edge = (uint16_t)(near_edge + VIEW_SPAN);
  m68k_flags_add16(c, VIEW_SPAN, near_edge, edge);
  return edge;
}

static void set_result(struct cpu *c, uint32_t result)
{
  c->d[0] = result;
  m68k_flags_move32(c, result);
}

void hand_042398(struct cpu *c)
{
  SYNC(0x042398);
  uint32_t self = c->a[0];
  uint16_t view_left = view_near_edge(c, rd16(camera_x));
  c->d[0] = (c->d[0] & 0xFFFF0000u) | view_left;
  uint16_t region_right = layout_region_object_right_x_read(self);
  m68k_flags_cmp16(c, region_right, view_left, (uint16_t)(view_left - region_right));
  if ((int16_t)view_left > (int16_t)region_right) {
    set_result(c, OFF_SCREEN);
    CHARGE(84 + 56 + 84 + 70 + 28 + 112);
    m68k_rts(c);
    return;
  }
  uint16_t view_right = view_far_edge(c, view_left);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | view_right;
  uint16_t region_left = layout_region_object_left_x_read(self);
  m68k_flags_cmp16(c, region_left, view_right, (uint16_t)(view_right - region_left));
  if ((int16_t)view_right < (int16_t)region_left) {
    set_result(c, OFF_SCREEN);
    CHARGE(84 + 56 + 84 + 56 + 56 + 84 + 70 + 28 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(84 + 56 + 84 + 56 + 56 + 84 + 56);
  SYNC(0x0423B0);

  self = c->a[0];
  uint16_t view_top = view_near_edge(c, rd16(camera_y));
  c->d[0] = (c->d[0] & 0xFFFF0000u) | view_top;
  uint16_t region_bottom = layout_region_object_bottom_y_read(self);
  m68k_flags_cmp16(c, region_bottom, view_top, (uint16_t)(view_top - region_bottom));
  if ((int16_t)view_top > (int16_t)region_bottom) {
    set_result(c, OFF_SCREEN);
    CHARGE(84 + 56 + 84 + 70 + 28 + 112);
    m68k_rts(c);
    return;
  }
  uint16_t view_bottom = view_far_edge(c, view_top);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | view_bottom;
  uint16_t region_top = layout_region_object_top_y_read(self);
  m68k_flags_cmp16(c, region_top, view_bottom, (uint16_t)(view_bottom - region_top));
  if ((int16_t)view_bottom < (int16_t)region_top) {
    set_result(c, OFF_SCREEN);
    CHARGE(84 + 56 + 84 + 56 + 56 + 84 + 70 + 28 + 112);
    m68k_rts(c);
    return;
  }
  set_result(c, ON_SCREEN);
  CHARGE(84 + 56 + 84 + 56 + 56 + 84 + 56 + 28 + 112);
  m68k_rts(c);
}
