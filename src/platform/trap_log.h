#ifndef TRAP_LOG_H
#define TRAP_LOG_H

#include <stdint.h>

enum { M68K_TRANSFERS = 32 };

struct m68k_transfer {
  uint32_t from, to;
  uint8_t kind;
};

extern struct m68k_transfers {
  struct m68k_transfer kept[M68K_TRANSFERS];
  unsigned count;
} m68k_transfers;

#endif
