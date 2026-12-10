#ifndef RUN_H
#define RUN_H

#include <stdint.h>

struct run_options {
  const char *rom, *movie, *out, *trace_hash, *trace_dump, *wav, *sound_log, *session_dir;
  unsigned frames, frame_every, state_every;
  unsigned long long trace_from, trace_count;
  int scale;
  int z80_held;
  int keyboard_too;
};

/* Whether this binary offers test configurations such as --z80-held: each
   backend defines it, and only the headless one (test and tool binaries)
   says yes, so nothing a player runs can select one. */
extern const int plat_test_configurations;

/* Whether this binary is the one a person plays (the SDL backend): only it
   records sessions and prints a reason when it exits (session.h). */
extern const int plat_interactive;

/* The session recorder and exit line (session.h); main() sets it when
   plat_interactive, NULL otherwise. run.c reaches session.c only through it
   because the scheduler test and the oracle rig link run.c without main.c
   and without session.c. */
struct session_hooks;
extern const struct session_hooks *plat_session;

/* Why plat_quit_requested() said yes, for the exit line; NULL when the
   backend does not know. */
const char *plat_quit_reason(void);

/* What the backend measured since the previous call, for the session's
   .audio file; a backend without a sound device or a window reports zeros. */
struct plat_frame_notes {
  unsigned audio_refills, audio_dropped;
  unsigned queued_before, queued_after;
  unsigned events;
  double events_ms, present_ms;
};
void plat_take_frame_notes(struct plat_frame_notes *notes);

/* --keyboard-too: keep the keyboard's game keys after a controller is used. */
void plat_keep_keyboard(int keep);

int run_parse_args(int argc, char **argv, struct run_options *o);
int run_begin(const struct run_options *o);
void run_frame_done(void);
unsigned run_pad(int port);
void run_end(void);

void io_reset(void);
void io_set_pad(int port, unsigned buttons);
void io_hold_z80(int held);

#endif
