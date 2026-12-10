/* The timing vectors on the rig's 68000 core: Musashi with the project's cost
   layer, stepped one instruction per m68k_execute(1) like oracle/rig/main.c,
   with the rig's refresh, refresh-skip and interrupt-entry rules. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "m68k.h"
#include "rules.h"

#include MUSASHI_HEADER
#include "timing.h"

#include "vectors.h"

static uint8_t memory[0x1000000];
static struct cpu cpu;
static unsigned long acks;

static unsigned read8(unsigned address) { return memory[address & 0xFFFFFF]; }

static unsigned read16(unsigned address)
{
  return (unsigned)(read8(address) << 8 | read8(address + 1));
}

static void write8(unsigned address, unsigned value) { memory[address & 0xFFFFFF] = (uint8_t)value; }

static void write16(unsigned address, unsigned value)
{
  write8(address, value >> 8);
  write8(address + 1, value);
}

unsigned int m68k_read_memory_8(unsigned int address) { return read8(address); }
unsigned int m68k_read_memory_16(unsigned int address) { return read16(address); }
unsigned int m68k_read_memory_32(unsigned int address) { return read16(address) << 16 | read16(address + 2); }
unsigned int m68k_read_disassembler_8(unsigned int address) { return read8(address); }
unsigned int m68k_read_disassembler_16(unsigned int address) { return read16(address); }
unsigned int m68k_read_disassembler_32(unsigned int address) { return m68k_read_memory_32(address); }
void m68k_write_memory_8(unsigned int address, unsigned int value) { write8(address, value); }
void m68k_write_memory_16(unsigned int address, unsigned int value) { write16(address, value); }

void m68k_write_memory_32(unsigned int address, unsigned int value)
{
  write16(address, value >> 16);
  write16(address + 2, value);
}

static int int_ack(int level)
{
  (void)level;
  cpu.cycles += rig_interrupt_entry_mclk(cpu.cycles);
  acks++;
  m68k_set_irq(0);
  return M68K_INT_ACK_AUTOVECTOR;
}

static void instruction_hook(unsigned int pc)
{
  (void)pc;
  rig_refresh(&cpu);
}

static void put32(uint32_t address, uint32_t value)
{
  write16(address, value >> 16);
  write16(address + 2, value);
}

static void run_vector(const struct tv *v)
{
  memset(memory, 0, sizeof memory);
  put32(0x00, TV_STACK);
  put32(0x04, 0x200);
  put32(0x14, TV_HANDLER_PC);
  put32(0x70, TV_HANDLER_PC);
  put32(0x78, TV_HANDLER_PC);
  put32(0x80, TV_HANDLER_PC);
  for (int i = 0; i < v->code_len; i++) write16(TV_TEST_PC + 2u * (unsigned)i, v->code[i]);
  write16(TV_TEST_PC + 2u * (unsigned)v->code_len, 0x4E71);
  write16(TV_HANDLER_PC, 0x4E71);
  write16(TV_HANDLER_PC + 2, 0x4E71);
  for (int i = 0; i < 4; i++) write16(TV_DATA - 2 + 2u * (unsigned)i, v->data[i]);

  for (int i = 0; i < 8; i++) {
    m68k_set_reg((m68k_register_t)(M68K_REG_D0 + i), 0x11111110u + 2u * (unsigned)i);
    m68k_set_reg((m68k_register_t)(M68K_REG_A0 + i), TV_DATA + 0x100u * (unsigned)i);
  }
  m68k_set_reg(M68K_REG_D0, v->d0);
  m68k_set_reg(M68K_REG_D1, v->d1);
  m68k_set_reg(M68K_REG_D2, v->d2);
  m68k_set_reg(M68K_REG_SR, v->sr);
  m68k_set_reg(M68K_REG_A7, TV_STACK);
  m68k_set_reg(M68K_REG_PC, TV_TEST_PC);
  m68k_set_irq((unsigned)v->irq);
  memset(&cpu, 0, sizeof cpu);
  cpu.cycles = v->start;
  cpu.refresh_deadline = (int64_t)v->start + v->deadline_offset;

  for (int step = 0; step < 4; step++) {
    if ((m68k_get_reg(NULL, M68K_REG_PC) & 0xFFFFFF) == v->stop) break;
    acks = 0;
    m68k_timing_busy_cycles = -1;
    int used = m68k_execute(1);
    used -= (int)(44 * acks);
    rig_refresh_skip(&cpu, m68k_timing_busy_cycles);
    cpu.cycles += (int64_t)used * MCLK_PER_CPU_CYCLE;
  }
  tv_print(stdout, v, (uint32_t)(cpu.cycles - v->start), (uint32_t)cpu.refresh_deadline,
           m68k_get_reg(NULL, M68K_REG_D0), (uint16_t)m68k_get_reg(NULL, M68K_REG_SR),
           m68k_get_reg(NULL, M68K_REG_PC) & 0xFFFFFF);
}

int main(void)
{
  m68k_init();
  m68k_set_cpu_type(M68K_CPU_TYPE_68000);
  m68k_timing_install();
  m68k_set_int_ack_callback(int_ack);
  put32(0x00, TV_STACK);
  put32(0x04, 0x200);
  m68k_pulse_reset();
  m68k_execute(1);
  m68k_set_instr_hook_callback(instruction_hook);

  tv_build();
  for (int i = 0; i < tv_count; i++) run_vector(&tv_list[i]);
  return 0;
}
