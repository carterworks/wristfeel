#ifndef STAGE2_H
#define STAGE2_H

/*
 * GENERATED from db/names (functions.txt, structs.txt, ram.txt) and one signature line per stage-2 function, once
 * names.h stops mapping the names of stage-2 functions to fn_XXXXXX. Written by hand here: the generator does not
 * exist yet.
 */

#include <stdint.h>

typedef uint32_t object_slot;

#define player_grab_step 0xFFE536u

int8_t object_step_against_motion(object_slot object);
void player_grab_begin(object_slot player);
void player_grab_start_ramp(object_slot player);
void player_grab_steer(object_slot player);

/*
 * A still-translated callee is reached through a generated stub. The stub must push the return address the
 * original pushes at that call, so each call expression is identified by its source line; the verifier checks that
 * the dynamic sequence of (callee, line) equals the original's sequence of (callee, return address).
 */
void sound_command_push_site(unsigned line, uint8_t command);
#define sound_command_push(command) sound_command_push_site(__LINE__, (command))

#endif
