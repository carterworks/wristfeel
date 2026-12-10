#ifndef TRAP_LOG_H
#define TRAP_LOG_H

#include <stdint.h>

struct cpu;

/* What the 68000 runtime keeps for a trap report: the last indirect transfers
   through m68k_jump, and a hook that m68k_trap and m68k_trap_unknown call
   with the line they printed, just before the game exits. The hook is a
   pointer so that the runtime links without the report code (the scheduler
   and runtime tests link m68k_rt.c alone). */

enum { M68K_TRANSFERS = 32 };

struct m68k_transfer {
  uint32_t from, to;
  uint8_t kind;
};

extern struct m68k_transfer m68k_transfers[M68K_TRANSFERS];
extern unsigned m68k_transfer_count;
extern void (*m68k_trap_hook)(struct cpu *c, const char *line);

#endif
