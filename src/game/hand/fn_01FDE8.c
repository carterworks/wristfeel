#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FACING_BIT 0x01
#define PREFERRED_TILE_ATTRIBUTES 2

static uint32_t with_low_word(uint32_t reg, uint16_t low_word)
{
  return (reg & 0xFFFF0000u) | low_word;
}

static uint32_t with_low_byte(uint32_t reg, uint8_t low_byte)
{
  return (reg & 0xFFFFFF00u) | low_byte;
}

static void prefer_other_attributes(struct cpu *c, uint32_t other_hit)
{
  uint16_t other_attributes = terrain_probe_hit_tile_attributes_read(other_hit);
  m68k_flags_cmp16(c, PREFERRED_TILE_ATTRIBUTES, other_attributes,
                   (uint16_t)(other_attributes - PREFERRED_TILE_ATTRIBUTES));
  if (other_attributes != PREFERRED_TILE_ATTRIBUTES) {
    CHARGE(112 + 70);
    return;
  }
  c->d[5] = with_low_word(c->d[5], other_attributes);
  m68k_flags_move16(c, other_attributes);
  CHARGE(112 + 56 + 84);
}

void hand_01FDE8(struct cpu *c)
{
  SYNC(0x01FDE8);

  uint32_t first_hit = terrain_probe_first_hit;
  uint32_t second_hit = terrain_probe_second_hit;
  c->d[0] = with_low_byte(c->d[0], terrain_probe_hit_terrain_class_read(second_hit));
  c->d[5] = with_low_word(c->d[5], terrain_probe_hit_tile_attributes_read(second_hit));
  uint16_t second_distance = (uint16_t)c->d[3];
  uint16_t first_distance = (uint16_t)c->d[4];
  m68k_flags_cmp16(c, first_distance, second_distance,
                   (uint16_t)(second_distance - first_distance));
  CHARGE(84 + 84 + 28);
  int take_first;
  if (second_distance == first_distance) {
    uint8_t facing = object_slot_facing_read(c->a[0]);
    c->z = (uint8_t)((facing & FACING_BIT) == 0);
    take_first = (facing & FACING_BIT) != 0;
    CHARGE(70 + 112);
    if (take_first)
      CHARGE(56 + 70);
    else
      CHARGE(70);
  } else if ((int16_t)second_distance < (int16_t)first_distance) {
    take_first = 0;
    CHARGE(56 + 70);
  } else {
    take_first = 1;
    CHARGE(56 + 56);
  }

  if (take_first) {
    c->d[6] = 0;
    c->d[3] = with_low_word(c->d[3], first_distance);
    c->d[0] = with_low_byte(c->d[0], terrain_probe_hit_terrain_class_read(first_hit));
    c->d[5] = with_low_word(c->d[5], terrain_probe_hit_tile_attributes_read(first_hit));
    CHARGE(28 + 28 + 84 + 84);
    prefer_other_attributes(c, second_hit);
  } else {
    c->d[6] = 1;
    CHARGE(28);
    prefer_other_attributes(c, first_hit);
  }
  CHARGE(112);
  m68k_rts(c);
}
