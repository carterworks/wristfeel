#include <string.h>

#include "z80.h"

#include "z80_oracle.h"

#define Z80_ORACLE_LOG_CAPACITY 4096
#define Z80_ORACLE_MEMORY_SIZE 0x10000

static unsigned char memory[Z80_ORACLE_MEMORY_SIZE];
static z80_oracle_log_entry log_entries[Z80_ORACLE_LOG_CAPACITY];
static size_t log_used;
static unsigned log_dropped;
static uint64_t total_tstates;

static z80_oracle_port_in_fn port_in_fn;
static void *port_in_context;
static z80_oracle_port_out_fn port_out_fn;
static void *port_out_context;

static void log_access(char kind, uint16_t address, uint8_t value)
{
  if (log_used < Z80_ORACLE_LOG_CAPACITY)
  {
    log_entries[log_used].kind = kind;
    log_entries[log_used].address = address;
    log_entries[log_used].value = value;
    log_used++;
  }
  else
  {
    log_dropped++;
  }
}

static unsigned char oracle_read_memory(unsigned int address)
{
  uint8_t value = memory[address & 0xFFFF];
  log_access(Z80_ORACLE_LOG_READ, (uint16_t)address, value);
  return value;
}

static void oracle_write_memory(unsigned int address, unsigned char value)
{
  log_access(Z80_ORACLE_LOG_WRITE, (uint16_t)address, value);
  memory[address & 0xFFFF] = value;
}

static unsigned char oracle_read_port(unsigned int port)
{
  uint8_t value = port_in_fn ? port_in_fn((uint16_t)port, port_in_context) : 0xFF;
  log_access(Z80_ORACLE_LOG_PORT_IN, (uint16_t)port, value);
  return value;
}

static void oracle_write_port(unsigned int port, unsigned char value)
{
  log_access(Z80_ORACLE_LOG_PORT_OUT, (uint16_t)port, value);
  if (port_out_fn)
    port_out_fn((uint16_t)port, value, port_out_context);
}

static int oracle_irq_callback(int irqline)
{
  (void)irqline;
  return 0xFF;
}

static void publish_memory_map(void)
{
  unsigned page;
  for (page = 0; page < 64; page++)
  {
    z80_readmap[page] = memory + page * 1024;
    z80_writemap[page] = memory + page * 1024;
  }
}

void z80_oracle_init(void)
{
  z80_init(NULL, oracle_irq_callback);
  publish_memory_map();
  z80_readmem = oracle_read_memory;
  z80_writemem = oracle_write_memory;
  z80_readport = oracle_read_port;
  z80_writeport = oracle_write_port;
  z80_oracle_reset();
}

void z80_oracle_reset(void)
{
  z80_init(NULL, oracle_irq_callback);
  publish_memory_map();
  z80_readmem = oracle_read_memory;
  z80_writemem = oracle_write_memory;
  z80_readport = oracle_read_port;
  z80_writeport = oracle_write_port;
  z80_reset();
  memset(memory, 0, sizeof(memory));
  z80_oracle_log_clear();
  total_tstates = 0;
}

uint8_t *z80_oracle_memory(void)
{
  return memory;
}

void z80_oracle_get_state(z80_oracle_state *state)
{
  memset(state, 0, sizeof(*state));
  state->a = Z80.af.b.h;
  state->f = Z80.af.b.l;
  state->b = Z80.bc.b.h;
  state->c = Z80.bc.b.l;
  state->d = Z80.de.b.h;
  state->e = Z80.de.b.l;
  state->h = Z80.hl.b.h;
  state->l = Z80.hl.b.l;
  state->a2 = Z80.af2.b.h;
  state->f2 = Z80.af2.b.l;
  state->b2 = Z80.bc2.b.h;
  state->c2 = Z80.bc2.b.l;
  state->d2 = Z80.de2.b.h;
  state->e2 = Z80.de2.b.l;
  state->h2 = Z80.hl2.b.h;
  state->l2 = Z80.hl2.b.l;
  state->ix = (uint16_t)Z80.ix.d;
  state->iy = (uint16_t)Z80.iy.d;
  state->sp = (uint16_t)Z80.sp.d;
  state->pc = (uint16_t)Z80.pc.d;
  state->wz = (uint16_t)Z80.wz.d;
  state->i = Z80.i;
  state->r = Z80.r;
  state->r2 = Z80.r2;
  state->iff1 = Z80.iff1;
  state->iff2 = Z80.iff2;
  state->im = Z80.im;
  state->halted = Z80.halt;
  state->after_ei = Z80.after_ei;
}

void z80_oracle_set_state(const z80_oracle_state *state)
{
  Z80.af.b.h = state->a;
  Z80.af.b.l = state->f;
  Z80.bc.b.h = state->b;
  Z80.bc.b.l = state->c;
  Z80.de.b.h = state->d;
  Z80.de.b.l = state->e;
  Z80.hl.b.h = state->h;
  Z80.hl.b.l = state->l;
  Z80.af2.b.h = state->a2;
  Z80.af2.b.l = state->f2;
  Z80.bc2.b.h = state->b2;
  Z80.bc2.b.l = state->c2;
  Z80.de2.b.h = state->d2;
  Z80.de2.b.l = state->e2;
  Z80.hl2.b.h = state->h2;
  Z80.hl2.b.l = state->l2;
  Z80.ix.d = state->ix;
  Z80.iy.d = state->iy;
  Z80.sp.d = state->sp;
  Z80.pc.d = state->pc;
  Z80.wz.d = state->wz;
  Z80.i = state->i;
  Z80.r = state->r;
  Z80.r2 = state->r2;
  Z80.iff1 = state->iff1;
  Z80.iff2 = state->iff2;
  Z80.im = state->im;
  Z80.halt = state->halted;
  Z80.after_ei = state->after_ei;
  Z80.cycles = 0;
}

int z80_oracle_step(void)
{
  uint32_t master_clocks;

  z80_oracle_log_clear();
  Z80.cycles = 0;
  z80_run(1);
  master_clocks = Z80.cycles;
  total_tstates += master_clocks / Z80_ORACLE_MASTER_CLOCKS_PER_TSTATE;
  return (int)(master_clocks / Z80_ORACLE_MASTER_CLOCKS_PER_TSTATE);
}

void z80_oracle_set_irq(int asserted)
{
  z80_set_irq_line(asserted ? ASSERT_LINE : CLEAR_LINE);
}

void z80_oracle_set_nmi(int asserted)
{
  z80_set_nmi_line(asserted ? ASSERT_LINE : CLEAR_LINE);
}

void z80_oracle_log_clear(void)
{
  log_used = 0;
  log_dropped = 0;
}

size_t z80_oracle_log_count(void)
{
  return log_used;
}

const z80_oracle_log_entry *z80_oracle_log_at(size_t index)
{
  return index < log_used ? &log_entries[index] : NULL;
}

unsigned z80_oracle_log_dropped(void)
{
  return log_dropped;
}

void z80_oracle_set_port_in(z80_oracle_port_in_fn fn, void *context)
{
  port_in_fn = fn;
  port_in_context = context;
}

void z80_oracle_set_port_out(z80_oracle_port_out_fn fn, void *context)
{
  port_out_fn = fn;
  port_out_context = context;
}

uint64_t z80_oracle_total_tstates(void)
{
  return total_tstates;
}
