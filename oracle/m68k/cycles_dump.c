#include <stdio.h>

#include "m68k.h"
#include "timing.h"

extern unsigned char m68ki_cycles[][0x10000];

unsigned int m68k_read_memory_8(unsigned int address) { (void)address; return 0; }
unsigned int m68k_read_memory_16(unsigned int address) { (void)address; return 0; }
unsigned int m68k_read_memory_32(unsigned int address) { (void)address; return 0; }
unsigned int m68k_read_disassembler_8(unsigned int address) { (void)address; return 0; }
unsigned int m68k_read_disassembler_16(unsigned int address) { (void)address; return 0; }
unsigned int m68k_read_disassembler_32(unsigned int address) { (void)address; return 0; }
void m68k_write_memory_8(unsigned int address, unsigned int value) { (void)address; (void)value; }
void m68k_write_memory_16(unsigned int address, unsigned int value) { (void)address; (void)value; }
void m68k_write_memory_32(unsigned int address, unsigned int value) { (void)address; (void)value; }

static int valid_68000_instruction(unsigned int op)
{
	if (!m68k_is_valid_instruction(op, M68K_CPU_TYPE_68000))
		return 0;
	/* Musashi counts the 68000 line-A/line-F exception traps as instructions. */
	return (op & 0xF000) != 0xA000 && (op & 0xF000) != 0xF000;
}

int main(int argc, char **argv)
{
	unsigned char cycles[0x10000];
	FILE *file;
	unsigned int op;

	if (argc != 2)
	{
		fprintf(stderr, "usage: %s <output-file>\n", argv[0]);
		return 1;
	}

	m68k_init();
	m68k_set_cpu_type(M68K_CPU_TYPE_68000);
	m68k_timing_install();

	for (op = 0; op < 0x10000; op++)
	{
		if (valid_68000_instruction(op))
			cycles[op] = m68ki_cycles[0][op];
		else
			cycles[op] = 0;
	}

	file = fopen(argv[1], "wb");
	if (file == NULL)
	{
		perror(argv[1]);
		return 1;
	}
	if (fwrite(cycles, sizeof(cycles), 1, file) != 1)
	{
		perror(argv[1]);
		fclose(file);
		return 1;
	}
	if (fclose(file) != 0)
	{
		perror(argv[1]);
		return 1;
	}

	return 0;
}
