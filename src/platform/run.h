#ifndef RUN_H
#define RUN_H

#include <stdint.h>

struct run_options {
  const char *rom, *movie, *out, *wav, *session_dir;
  unsigned frames, frame_every;
  int scale;
  int keyboard_too;
};

extern const int plat_interactive;

struct session_hooks;
extern const struct session_hooks *plat_session;

const char *plat_quit_reason(void);

struct plat_frame_notes {
  unsigned audio_refills, audio_dropped;
  unsigned queued_before, queued_after;
  unsigned events;
  double events_ms, present_ms;
};
void plat_take_frame_notes(struct plat_frame_notes *notes);

void plat_keep_keyboard(int keep);

int run_parse_args(int argc, char **argv, struct run_options *o);
int run_begin(const struct run_options *o);
void run_frame_done(void);
unsigned run_pad(int port);
void run_end(void);

void io_reset(void);
void io_set_pad(int port, unsigned buttons);

#endif
