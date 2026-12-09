Z80_ORACLE_LIB := $(BUILD)/oracle/libz80oracle.a
Z80_ORACLE_OBJDIR := $(BUILD)/oracle/z80-obj
Z80_ORACLE_DIR := $(BUILD)/oracle/z80

GPGX_CORE_DIR := $(GPGX_SRC)/core

Z80_ORACLE_INC := -Ioracle/z80 -Ioracle/refemu -I$(GPGX_CORE_DIR) -I$(GPGX_CORE_DIR)/z80 \
  -I$(GPGX_CORE_DIR)/m68k -I$(GPGX_CORE_DIR)/sound -I$(GPGX_CORE_DIR)/input_hw \
  -I$(GPGX_CORE_DIR)/cart_hw -I$(GPGX_CORE_DIR)/cart_hw/svp -I$(GPGX_CORE_DIR)/cd_hw \
  -I$(GPGX_CORE_DIR)/ntsc -I$(GPGX_CORE_DIR)/debug -I$(GPGX_SRC)/sdl

Z80_ORACLE_CFLAGS := -O2 -std=gnu99 -fcommon -w -DLSB_FIRST -DUSE_32BPP_RENDERING \
  -DHOOK_CPU -DMAXROMSIZE=33554432 -DHAVE_YM3438_CORE -DHAVE_OPLL_CORE -DHAVE_ALLOCA_H

Z80_ORACLE_OBJS := $(Z80_ORACLE_OBJDIR)/z80_core.o $(Z80_ORACLE_OBJDIR)/z80_oracle.o

$(Z80_ORACLE_OBJDIR)/z80_core.o: $(GPGX_CORE_DIR)/z80/z80.c oracle/refemu/osd.h
	@mkdir -p $(dir $@)
	$(CC) -c $(Z80_ORACLE_CFLAGS) $(Z80_ORACLE_INC) $< -o $@

$(Z80_ORACLE_OBJDIR)/z80_oracle.o: oracle/z80/z80_oracle.c oracle/z80/z80_oracle.h
	@mkdir -p $(dir $@)
	$(CC) -c $(Z80_ORACLE_CFLAGS) $(Z80_ORACLE_INC) $< -o $@

$(Z80_ORACLE_LIB): $(Z80_ORACLE_OBJS)
	@mkdir -p $(dir $@)
	ar rcs $@ $^

$(Z80_ORACLE_DIR)/z80_selftest: oracle/z80/selftest.c oracle/z80/z80_oracle.h $(Z80_ORACLE_LIB)
	@mkdir -p $(dir $@)
	$(CC) -O1 -w -Ioracle/z80 $< $(Z80_ORACLE_LIB) -o $@

$(Z80_ORACLE_DIR)/z80_opcode_table: oracle/z80/opcode_table.c oracle/z80/z80_oracle.h $(Z80_ORACLE_LIB)
	@mkdir -p $(dir $@)
	$(CC) -O1 -w -Ioracle/z80 $< $(Z80_ORACLE_LIB) -o $@

.PHONY: oracle-z80 oracle-z80-table check-z80-oracle

oracle-z80: $(Z80_ORACLE_LIB)

oracle-z80-table: $(Z80_ORACLE_DIR)/z80_opcode_table
	@mkdir -p $(BUILD)/oracle
	$< > $(BUILD)/oracle/z80_opcodes.txt
	@printf 'wrote %s\n' $(BUILD)/oracle/z80_opcodes.txt

check-z80-oracle: $(Z80_ORACLE_DIR)/z80_selftest
	@$(Z80_ORACLE_DIR)/z80_selftest

oracle: oracle-z80
