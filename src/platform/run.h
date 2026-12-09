#ifndef RUN_H
#define RUN_H

#include <stdint.h>

struct run_options {
  const char *rom, *movie, *out, *trace_hash, *trace_dump;
  unsigned frames, frame_every, state_every;
  unsigned long long trace_from, trace_count;
  int scale;
};

int run_parse_args(int argc, char **argv, struct run_options *o);
int run_begin(const struct run_options *o);
void run_frame_done(void);
unsigned run_pad(int port);
void run_end(void);

void io_reset(void);
void io_set_pad(int port, unsigned buttons);
extern uint8_t z80_ram[0x2000];

#endif
