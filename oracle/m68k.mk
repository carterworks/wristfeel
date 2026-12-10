M68K_ORACLE := $(BUILD)/oracle
MUSASHI_OBJDIR := $(M68K_ORACLE)/musashi
MUSASHI_INC := -Ioracle/m68k -I$(MUSASHI_OBJDIR) -I$(MUSASHI_SRC)
MUSASHI_CFLAGS := -O2 -w -DMUSASHI_CNF='"m68kconf.h"' -include oracle/m68k/m68kconf.h

MUSASHI_GENERATOR := $(MUSASHI_OBJDIR)/m68kmake
MUSASHI_OPS_STAMP := $(MUSASHI_OBJDIR)/m68kops.stamp

MUSASHI_OBJS := \
  $(MUSASHI_OBJDIR)/m68kcpu.o \
  $(MUSASHI_OBJDIR)/m68kops.o \
  $(MUSASHI_OBJDIR)/m68kdasm.o \
  $(MUSASHI_OBJDIR)/softfloat.o \
  $(MUSASHI_OBJDIR)/timing.o

export MUSASHI_OBJS MUSASHI_INC

$(MUSASHI_GENERATOR): $(MUSASHI_SRC)/m68kmake.c
	@mkdir -p $(dir $@)
	$(CC) -O2 -w $< -o $@

$(MUSASHI_OPS_STAMP): $(MUSASHI_GENERATOR) $(MUSASHI_SRC)/m68k_in.c
	$(MUSASHI_GENERATOR) $(MUSASHI_OBJDIR) $(MUSASHI_SRC)/m68k_in.c
	@touch $@

# The generator writes m68kops.c and m68kops.h together with the stamp.
$(MUSASHI_OBJDIR)/m68kops.c $(MUSASHI_OBJDIR)/m68kops.h: $(MUSASHI_OPS_STAMP) ;

$(MUSASHI_OBJDIR)/m68kcpu.o: $(MUSASHI_SRC)/m68kcpu.c $(MUSASHI_SRC)/m68kfpu.c $(MUSASHI_SRC)/m68kmmu.h $(MUSASHI_OPS_STAMP) oracle/m68k/m68kconf.h
	@mkdir -p $(dir $@)
	$(CC) -c $(MUSASHI_CFLAGS) $(MUSASHI_INC) $< -o $@

$(MUSASHI_OBJDIR)/m68kops.o: $(MUSASHI_OBJDIR)/m68kops.c $(MUSASHI_OPS_STAMP) oracle/m68k/m68kconf.h
	@mkdir -p $(dir $@)
	$(CC) -c $(MUSASHI_CFLAGS) $(MUSASHI_INC) $< -o $@

$(MUSASHI_OBJDIR)/m68kdasm.o: $(MUSASHI_SRC)/m68kdasm.c oracle/m68k/m68kconf.h
	@mkdir -p $(dir $@)
	$(CC) -c $(MUSASHI_CFLAGS) $(MUSASHI_INC) $< -o $@

$(MUSASHI_OBJDIR)/timing.o: oracle/m68k/timing.c oracle/m68k/timing.h $(MUSASHI_OPS_STAMP) oracle/m68k/m68kconf.h
	@mkdir -p $(dir $@)
	$(CC) -c $(MUSASHI_CFLAGS) $(MUSASHI_INC) $< -o $@

$(MUSASHI_OBJDIR)/softfloat.o: $(MUSASHI_SRC)/softfloat/softfloat.c
	@mkdir -p $(dir $@)
	$(CC) -c -O2 -w $(MUSASHI_INC) $< -o $@

$(M68K_ORACLE)/m68k_dasm_dump: oracle/m68k/dasm_dump.c $(MUSASHI_OBJS)
	@mkdir -p $(dir $@)
	$(CC) $(MUSASHI_CFLAGS) $(MUSASHI_INC) $^ -lm -o $@

$(M68K_ORACLE)/dasm_all.txt: $(M68K_ORACLE)/m68k_dasm_dump
	$< > $@

$(M68K_ORACLE)/m68k_cycles_dump: oracle/m68k/cycles_dump.c $(MUSASHI_OBJS)
	@mkdir -p $(dir $@)
	$(CC) $(MUSASHI_CFLAGS) $(MUSASHI_INC) $^ -lm -o $@

$(M68K_ORACLE)/musashi_cycles.bin: $(M68K_ORACLE)/m68k_cycles_dump
	$< $@

.PHONY: oracle-m68k check-decode
oracle-m68k: $(M68K_ORACLE)/dasm_all.txt $(M68K_ORACLE)/musashi_cycles.bin
oracle: oracle-m68k

check-decode: $(M68K_ORACLE)/dasm_all.txt
	python3 tools/check_decode.py $(M68K_ORACLE)/dasm_all.txt
