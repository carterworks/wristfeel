#ifndef Z80_ORACLE_H
#define Z80_ORACLE_H

#include <stddef.h>
#include <stdint.h>

/* The reference core counts master-clock cycles internally; one Z80 T-state is
   15 of them (every entry in its cycle tables is written as n*15). */
#define Z80_ORACLE_MASTER_CLOCKS_PER_TSTATE 15

typedef struct
{
  uint8_t a, f, b, c, d, e, h, l;
  uint8_t a2, f2, b2, c2, d2, e2, h2, l2;
  uint16_t ix, iy, sp, pc;
  uint16_t wz;
  uint8_t i, r, r2;
  uint8_t iff1, iff2, im;
  uint8_t halted;
  uint8_t after_ei;
} z80_oracle_state;

enum
{
  Z80_ORACLE_LOG_READ = 'R',
  Z80_ORACLE_LOG_WRITE = 'W',
  Z80_ORACLE_LOG_PORT_IN = 'I',
  Z80_ORACLE_LOG_PORT_OUT = 'O'
};

typedef struct
{
  char kind;
  uint16_t address;
  uint8_t value;
} z80_oracle_log_entry;

void z80_oracle_init(void);

void z80_oracle_reset(void);

uint8_t *z80_oracle_memory(void);

void z80_oracle_get_state(z80_oracle_state *state);
void z80_oracle_set_state(const z80_oracle_state *state);

/* A pending IRQ makes this accept the interrupt instead of executing an
   instruction, and clears the access log before either. */
int z80_oracle_step(void);

void z80_oracle_set_irq(int asserted);

/* This core takes an NMI inside the setter, not at the next instruction
   boundary, so the cost is not returned by z80_oracle_step(). */
void z80_oracle_set_nmi(int asserted);

void z80_oracle_log_clear(void);
size_t z80_oracle_log_count(void);
const z80_oracle_log_entry *z80_oracle_log_at(size_t index);
unsigned z80_oracle_log_dropped(void);

typedef uint8_t (*z80_oracle_port_in_fn)(uint16_t port, void *context);
typedef void (*z80_oracle_port_out_fn)(uint16_t port, uint8_t value, void *context);

void z80_oracle_set_port_in(z80_oracle_port_in_fn fn, void *context);
void z80_oracle_set_port_out(z80_oracle_port_out_fn fn, void *context);

uint64_t z80_oracle_total_tstates(void);

#endif
