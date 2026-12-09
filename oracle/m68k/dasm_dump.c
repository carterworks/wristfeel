#include <stdio.h>
#include <stdint.h>

#include "m68k.h"

#define MEM_SIZE 0x10000
#define OPCODE_ADDR 0x1000

static uint8_t memory[MEM_SIZE];

static unsigned int read8(unsigned int address)
{
	return memory[address & (MEM_SIZE - 1)];
}

static unsigned int read16(unsigned int address)
{
	return (read8(address) << 8) | read8(address + 1);
}

static unsigned int read32(unsigned int address)
{
	return (read16(address) << 16) | read16(address + 2);
}

static void write8(unsigned int address, unsigned int value)
{
	memory[address & (MEM_SIZE - 1)] = (uint8_t)value;
}

static void write16(unsigned int address, unsigned int value)
{
	write8(address, value >> 8);
	write8(address + 1, value);
}

static void write32(unsigned int address, unsigned int value)
{
	write16(address, value >> 16);
	write16(address + 2, value);
}

static int valid_68000_instruction(unsigned int op)
{
	if (!m68k_is_valid_instruction(op, M68K_CPU_TYPE_68000))
		return 0;
	/* Musashi counts the 68000 line-A/line-F exception traps as instructions. */
	return (op & 0xF000) != 0xA000 && (op & 0xF000) != 0xF000;
}

unsigned int m68k_read_memory_8(unsigned int address) { return read8(address); }
unsigned int m68k_read_memory_16(unsigned int address) { return read16(address); }
unsigned int m68k_read_memory_32(unsigned int address) { return read32(address); }
unsigned int m68k_read_disassembler_8(unsigned int address) { return read8(address); }
unsigned int m68k_read_disassembler_16(unsigned int address) { return read16(address); }
unsigned int m68k_read_disassembler_32(unsigned int address) { return read32(address); }
void m68k_write_memory_8(unsigned int address, unsigned int value) { write8(address, value); }
void m68k_write_memory_16(unsigned int address, unsigned int value) { write16(address, value); }
void m68k_write_memory_32(unsigned int address, unsigned int value) { write32(address, value); }

int main(void)
{
	static const unsigned int patterns[2][4] = {
		{0x0012, 0x3456, 0x0078, 0x1ABC},
		{0xFEF0, 0x8642, 0xA8E4, 0x2222},
	};
	char text[256];
	unsigned int op;
	int p;

	for (op = 0; op <= 0xFFFF; op++)
	{
		for (p = 0; p < 2; p++)
		{
			unsigned int valid;
			unsigned int len;
			int i;

			write16(OPCODE_ADDR, op);
			for (i = 0; i < 4; i++)
				write16(OPCODE_ADDR + 2 + i * 2, patterns[p][i]);

			valid = valid_68000_instruction(op) ? 1 : 0;
			len = m68k_disassemble(text, OPCODE_ADDR, M68K_CPU_TYPE_68000) & 0xFFFF;

			printf("%04X %04X %04X %04X %04X %u %u %s\n",
			       op, patterns[p][0], patterns[p][1], patterns[p][2], patterns[p][3],
			       valid, len, text);
		}
	}

	return 0;
}
