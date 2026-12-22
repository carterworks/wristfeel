#ifndef TRAP_LOG_H
#define TRAP_LOG_H

#include <stdint.h>

struct cpu;

enum { M68K_TRANSFERS = 32 };

struct m68k_transfer {
  uint32_t from, to;
  uint8_t kind;
};

extern struct m68k_transfer m68k_transfers[M68K_TRANSFERS];
extern unsigned m68k_transfer_count;
extern void (*m68k_trap_hook)(struct cpu *c, const char *line);

#endif
