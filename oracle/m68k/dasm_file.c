#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>

#include "m68k.h"

#define ADDRESS_SPACE (16u << 20)

static uint8_t memory[ADDRESS_SPACE];

static unsigned int read8(unsigned int address)
{
	return memory[address & (ADDRESS_SPACE - 1)];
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
	memory[address & (ADDRESS_SPACE - 1)] = (uint8_t)value;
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

unsigned int m68k_read_memory_8(unsigned int address) { return read8(address); }
unsigned int m68k_read_memory_16(unsigned int address) { return read16(address); }
unsigned int m68k_read_memory_32(unsigned int address) { return read32(address); }
unsigned int m68k_read_disassembler_8(unsigned int address) { return read8(address); }
unsigned int m68k_read_disassembler_16(unsigned int address) { return read16(address); }
unsigned int m68k_read_disassembler_32(unsigned int address) { return read32(address); }
void m68k_write_memory_8(unsigned int address, unsigned int value) { write8(address, value); }
void m68k_write_memory_16(unsigned int address, unsigned int value) { write16(address, value); }
void m68k_write_memory_32(unsigned int address, unsigned int value) { write32(address, value); }

static unsigned int parse_hex(const char *text)
{
	char *end;
	unsigned long value = strtoul(text, &end, 16);
	if (end == text || *end) {
		fprintf(stderr, "not a hex number: %s\n", text);
		exit(2);
	}
	return (unsigned int)value;
}

int main(int argc, char **argv)
{
	if (argc != 5) {
		fprintf(stderr, "usage: m68k_dasm FILE BASE FROM TO\n");
		return 2;
	}

	const char *path = argv[1];
	unsigned int base = parse_hex(argv[2]);
	unsigned int from = parse_hex(argv[3]);
	unsigned int to = parse_hex(argv[4]);

	FILE *f = fopen(path, "rb");
	if (!f) {
		fprintf(stderr, "cannot open %s\n", path);
		return 1;
	}
	size_t size = fread(memory + (base & (ADDRESS_SPACE - 1)), 1, ADDRESS_SPACE - base, f);
	fclose(f);
	if (size == 0 && base < ADDRESS_SPACE) {
		fprintf(stderr, "cannot read %s\n", path);
		return 1;
	}

	char text[256];
	for (unsigned int pc = from; pc < to; ) {
		unsigned int len = m68k_disassemble(text, pc, M68K_CPU_TYPE_68000) & 0xFFFF;
		if (len == 0)
			len = 2;
		printf("%06X:", pc);
		for (unsigned int i = 0; i < len; i += 2)
			printf(" %04X", read16(pc + i));
		printf("  %s\n", text);
		pc += len;
	}

	return 0;
}
