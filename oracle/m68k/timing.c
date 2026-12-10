#include "m68kcpu.h"

#include "timing.h"

extern unsigned char m68ki_cycles[][0x10000];
extern void (*m68ki_instruction_jump_table[0x10000])(void);

int m68k_timing_busy_cycles = -1;

static void (*core_handler[0x10000])(void);
static unsigned char core_cost[0x10000];

static unsigned divu_cycles(uint32 dividend, uint32 divisor)
{
	if ((dividend >> 16) >= divisor)
		return 10;
	uint32 high = divisor << 16;
	uint32 remainder = dividend;
	unsigned cycles = 76;
	for (int step = 0; step < 15; step++) {
		if (remainder & 0x80000000u) {
			remainder = (remainder << 1) - high;
		} else {
			remainder <<= 1;
			cycles += 4;
			if (remainder >= high) {
				remainder -= high;
				cycles -= 2;
			}
		}
	}
	return cycles;
}

/* The magnitudes wrap like the reference's: |0x80000000| stays negative, so
   that dividend takes the non-overflow branch (timing_spec_2.md 2.2). */
static unsigned divs_cycles(sint32 dividend, sint32 divisor)
{
	sint32 dividend_magnitude = dividend < 0 ? (sint32)(0u - (uint32)dividend) : dividend;
	sint32 divisor_magnitude = divisor < 0 ? -divisor : divisor;
	unsigned cycles = dividend < 0 ? 14 : 12;
	if ((dividend_magnitude >> 16) >= divisor_magnitude)
		return cycles + 4;
	cycles += 110;
	if (divisor >= 0)
		cycles = dividend >= 0 ? cycles - 2 : cycles + 2;
	uint32 quotient = (uint32)(dividend_magnitude / divisor_magnitude);
	for (int step = 0; step < 15; step++) {
		quotient >>= 1;
		if (!(quotient & 1))
			cycles += 2;
	}
	return cycles;
}

static unsigned muls_cycles(uint32 source)
{
	uint32 transitions = ((source << 1) ^ source) & 0xFFFF;
	return 2 * (unsigned)__builtin_popcount(transitions);
}

/* The core's trap gives back the instruction's table cost; the reference
   keeps it, so a zero divide costs the trap plus the effective-address time. */
static void zero_divide(void)
{
	m68ki_exception_trap(EXCEPTION_ZERO_DIVIDE);
	USE_CYCLES(CYC_INSTRUCTION[REG_IR]);
}

static uint32 source_word(void)
{
	switch ((REG_IR >> 3) & 7) {
	case 0: return MASK_OUT_ABOVE_16(DY);
	case 2: return OPER_AY_AI_16();
	case 3: return OPER_AY_PI_16();
	case 4: return OPER_AY_PD_16();
	case 5: return OPER_AY_DI_16();
	case 6: return OPER_AY_IX_16();
	}
	switch (REG_IR & 7) {
	case 0: return OPER_AW_16();
	case 1: return OPER_AL_16();
	case 2: return OPER_PCDI_16();
	case 3: return OPER_PCIX_16();
	}
	return OPER_I_16();
}

/* Same results and flags as the core's own DIVU/DIVS/MULS handlers; only the
   time differs, which is why the operand is read here once and not by them. */
static void timed_divu(void)
{
	uint* r_dst = &DX;
	uint src = source_word();

	if (src == 0) {
		zero_divide();
		return;
	}
	uint quotient = *r_dst / src;
	uint remainder = *r_dst % src;
	unsigned cycles = divu_cycles(*r_dst, src);
	USE_CYCLES(cycles);
	if (quotient < 0x10000) {
		m68k_timing_busy_cycles = (int)cycles;
		FLAG_Z = quotient;
		FLAG_N = NFLAG_16(quotient);
		FLAG_V = VFLAG_CLEAR;
		FLAG_C = CFLAG_CLEAR;
		*r_dst = MASK_OUT_ABOVE_32(MASK_OUT_ABOVE_16(quotient) | (remainder << 16));
		return;
	}
	FLAG_V = VFLAG_SET;
}

static void timed_divs(void)
{
	uint* r_dst = &DX;
	sint src = MAKE_INT_16(source_word());

	if (src == 0) {
		zero_divide();
		return;
	}
	unsigned cycles = divs_cycles(MAKE_INT_32(*r_dst), src);
	USE_CYCLES(cycles);
	m68k_timing_busy_cycles = (int)cycles;
	if ((uint32)*r_dst == 0x80000000 && src == -1) {
		FLAG_Z = 0;
		FLAG_N = NFLAG_CLEAR;
		FLAG_V = VFLAG_CLEAR;
		FLAG_C = CFLAG_CLEAR;
		*r_dst = 0;
		return;
	}
	sint quotient = MAKE_INT_32(*r_dst) / src;
	sint remainder = MAKE_INT_32(*r_dst) % src;
	if (quotient == MAKE_INT_16(quotient)) {
		FLAG_Z = quotient;
		FLAG_N = NFLAG_16(quotient);
		FLAG_V = VFLAG_CLEAR;
		FLAG_C = CFLAG_CLEAR;
		*r_dst = MASK_OUT_ABOVE_32(MASK_OUT_ABOVE_16(quotient) | (remainder << 16));
		return;
	}
	FLAG_V = VFLAG_SET;
}

static void timed_muls(void)
{
	uint* r_dst = &DX;
	uint src = source_word();
	USE_CYCLES(muls_cycles(src));
	uint res = MASK_OUT_ABOVE_32(MAKE_INT_16(src) * MAKE_INT_16(MASK_OUT_ABOVE_16(*r_dst)));

	*r_dst = res;
	FLAG_Z = res;
	FLAG_N = NFLAG_32(res);
	FLAG_V = VFLAG_CLEAR;
	FLAG_C = CFLAG_CLEAR;
}

static void charge_high_bit(uint mask)
{
	if (mask & 0xFFFF0000u)
		USE_CYCLES(2);
}

static void timed_bit_register(void)
{
	uint* r_dst = &DY;
	uint mask = 1u << (DX & 0x1F);
	charge_high_bit(mask);
	FLAG_Z = *r_dst & mask;
	switch (REG_IR & 0x00C0) {
	case 0x0040: *r_dst ^= mask; break;
	case 0x0080: *r_dst &= ~mask; break;
	default: *r_dst |= mask; break;
	}
}

static void timed_bit_immediate(void)
{
	uint* r_dst = &DY;
	uint mask = 1u << (OPER_I_8() & 0x1F);
	charge_high_bit(mask);
	FLAG_Z = *r_dst & mask;
	switch (REG_IR & 0x00C0) {
	case 0x0040: *r_dst ^= mask; break;
	case 0x0080: *r_dst &= ~mask; break;
	default: *r_dst |= mask; break;
	}
}

/* MOVEM.L and register-count shifts: the core charges exactly the
   data-dependent part inside the handler (8 per register, 2 per count), which
   is the X of the refresh-skip test. */
static int core_busy_cycles(void)
{
	int before = m68ki_remaining_cycles;
	core_handler[REG_IR]();
	return before - m68ki_remaining_cycles;
}

static void reporting_movem(void)
{
	m68k_timing_busy_cycles = core_busy_cycles();
}

static void reporting_shift(void)
{
	int busy = core_busy_cycles();
	if (busy > 0)
		m68k_timing_busy_cycles = busy;
}

static int valid(unsigned op)
{
	return core_cost[op] != 0;
}

static void set_cost(unsigned op, unsigned cycles)
{
	if (valid(op))
		m68ki_cycles[0][op] = (unsigned char)cycles;
}

static void set_handler(unsigned op, void (*handler)(void))
{
	if (valid(op))
		m68ki_instruction_jump_table[op] = handler;
}

static int source_mode_valid(unsigned op)
{
	unsigned mode = (op >> 3) & 7;
	return mode != 1 && !(mode == 7 && (op & 7) > 4);
}

static int movem_long(unsigned op)
{
	unsigned mode = (op >> 3) & 7;
	return (op & 0xFBC0) == 0x48C0 && mode >= 2;
}

static int shift_by_register(unsigned op)
{
	return (op & 0xF020) == 0xE020 && ((op >> 6) & 3) != 3;
}

static void install_costs(void)
{
	for (unsigned r = 0; r < 8; r++) {
		unsigned x = r << 9;
		set_cost(0xD03C | x, 8);
		set_cost(0xD07C | x, 8);
		set_cost(0x903C | x, 8);
		set_cost(0x907C | x, 8);
		set_cost(0xC03C | x, 8);
		set_cost(0xC07C | x, 8);
		set_cost(0x803C | x, 8);
		set_cost(0x807C | x, 8);
		set_cost(0xD0FC | x, 12);
		set_cost(0x90FC | x, 12);
		set_cost(0x013C | x, 10);
		for (unsigned y = 0; y < 16; y++) {
			set_cost(0xD080 | x | y, 8);
			set_cost(0x9080 | x | y, 8);
			set_cost(0xD1C0 | x | y, 8);
			set_cost(0x91C0 | x | y, 8);
		}
		for (unsigned y = 0; y < 8; y++) {
			set_cost(0xC080 | x | y, 8);
			set_cost(0x8080 | x | y, 8);
			set_cost(0x5048 | x | y, 8);
			set_cost(0x0140 | x | y, 6);
			set_cost(0x0180 | x | y, 8);
			set_cost(0x01C0 | x | y, 6);
		}
	}
	for (unsigned y = 0; y < 8; y++) {
		set_cost(0x0280 | y, 16);
		set_cost(0x0840 | y, 10);
		set_cost(0x0880 | y, 12);
		set_cost(0x08C0 | y, 10);
		set_cost(0x4AD0 | y, 14);
		set_cost(0x4AD8 | y, 14);
		set_cost(0x4AE0 | y, 16);
		set_cost(0x4AE8 | y, 18);
		set_cost(0x4AF0 | y, 20);
	}
	set_cost(0x4AF8, 18);
	set_cost(0x4AF9, 22);
	for (unsigned op = 0x80C0; op < 0x10000; op++) {
		if ((op & 0xF1C0) == 0x80C0 && source_mode_valid(op))
			set_cost(op, core_cost[op] - 140u);
		if ((op & 0xF1C0) == 0x81C0 && source_mode_valid(op))
			set_cost(op, core_cost[op] - 158u);
	}
}

static void install_handlers(void)
{
	for (unsigned op = 0; op < 0x10000; op++) {
		if (!source_mode_valid(op))
			continue;
		if ((op & 0xF1C0) == 0x80C0)
			set_handler(op, timed_divu);
		else if ((op & 0xF1C0) == 0x81C0)
			set_handler(op, timed_divs);
		else if ((op & 0xF1C0) == 0xC1C0)
			set_handler(op, timed_muls);
	}
	for (unsigned r = 0; r < 8; r++) {
		for (unsigned y = 0; y < 8; y++) {
			set_handler(0x0140 | r << 9 | y, timed_bit_register);
			set_handler(0x0180 | r << 9 | y, timed_bit_register);
			set_handler(0x01C0 | r << 9 | y, timed_bit_register);
		}
	}
	for (unsigned y = 0; y < 8; y++) {
		set_handler(0x0840 | y, timed_bit_immediate);
		set_handler(0x0880 | y, timed_bit_immediate);
		set_handler(0x08C0 | y, timed_bit_immediate);
	}
	for (unsigned op = 0; op < 0x10000; op++) {
		if (movem_long(op))
			set_handler(op, reporting_movem);
		else if (shift_by_register(op))
			set_handler(op, reporting_shift);
	}
}

void m68k_timing_install(void)
{
	static int installed;
	if (installed)
		return;
	installed = 1;
	for (unsigned op = 0; op < 0x10000; op++) {
		core_cost[op] = m68ki_cycles[0][op];
		core_handler[op] = m68ki_instruction_jump_table[op];
	}
	install_costs();
	install_handlers();
}
