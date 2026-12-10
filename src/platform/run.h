#ifndef RUN_H
#define RUN_H

#include <stdint.h>

struct run_options {
  const char *rom, *movie, *out, *trace_hash, *trace_dump, *wav, *sound_log;
  unsigned frames, frame_every, state_every;
  unsigned long long trace_from, trace_count;
  int scale;
  int z80_held;
};

/* Whether this binary offers test configurations such as --z80-held: each
   backend defines it, and only the headless one (test and tool binaries)
   says yes, so nothing a player runs can select one. */
extern const int plat_test_configurations;

int run_parse_args(int argc, char **argv, struct run_options *o);
int run_begin(const struct run_options *o);
void run_frame_done(void);
unsigned run_pad(int port);
void run_end(void);

void io_reset(void);
void io_set_pad(int port, unsigned buttons);
void io_hold_z80(int held);

#endif
