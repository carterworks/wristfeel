#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NEXT_ROUTINE 0x01FC
#define NEXT_LAYER 1
#define OWN_FRAME 3

void hand_04F726(struct cpu *c)
{
  SYNC(0x04F726);

  uint32_t object = c->a[0];
  uint32_t next = (uint32_t)(int32_t)(int16_t)object_slot_next_read(object);
  object_slot_routine_write(next, NEXT_ROUTINE);
  object_slot_script_write(next, routine_1fc_sprite_script);
  object_slot_tile_base_write(next, object_slot_tile_base_read(object));
  object_slot_layer_write(next, NEXT_LAYER);
  object_slot_frame_write(object, OWN_FRAME);
  c->a[1] = next;
  m68k_flags_move8(c, OWN_FRAME);

  CHARGE(84 + 84 + 168 + 140 + 112 + 112 + 112);
  m68k_rts(c);
}
