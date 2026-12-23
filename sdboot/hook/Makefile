# The boot hook (README.md there): make  ->  build/hook.bin (what goes at flash 0x1fa000) and build/flash-with-hook.bin (the dump
# with the hook and the patched sector 0). Host only. SDK: the appotech-sdk checkout (its compiler, sd.c, FatFs, the board headers).
ROOT    := $(abspath ../..)
SDK     ?= $(ROOT)/appotech-sdk
DUMP    ?= $(ROOT)/dumps/stock-flash.bin
CROSS   ?= $(SDK)/toolchain/install/bin/or1k-appotech-elf-
BUILD   := build
CFLAGS  := -mappotech -fno-delayed-branch -fno-pic -Os -ffunction-sections -fdata-sections -fno-common -Wall -Wextra \
           -ffreestanding -I. -I$(BUILD) -I$(BUILD)/fatfs -I$(SDK)/include -I$(SDK)/boards/vision-211646 \
           -DAPX_SD_HIGH_SPEED=0
OBJS    := $(BUILD)/start.o $(BUILD)/hook.o $(BUILD)/sd.o $(BUILD)/ff.o

all: $(BUILD)/flash-with-hook.bin

$(BUILD)/stock.h: pack_hook.py $(DUMP) | $(BUILD)
	python3 pack_hook.py stock-h $(DUMP) $@
$(BUILD)/start.o: start.S | $(BUILD)
	$(CROSS)gcc $(CFLAGS) -c $< -o $@
# FatFs read only: its three files copied next to this folder's ffconf.h (ff.h includes "ffconf.h" from its own folder)
$(BUILD)/fatfs/ff.h: $(SDK)/third_party/fatfs/ff.c $(SDK)/third_party/fatfs/ff.h $(SDK)/third_party/fatfs/diskio.h ffconf.h | $(BUILD)
	mkdir -p $(BUILD)/fatfs && cp $(SDK)/third_party/fatfs/ff.c $(SDK)/third_party/fatfs/ff.h $(SDK)/third_party/fatfs/diskio.h ffconf.h $(BUILD)/fatfs/
$(BUILD)/hook.o: hook.c $(BUILD)/stock.h $(BUILD)/fatfs/ff.h | $(BUILD)
	$(CROSS)gcc $(CFLAGS) -c $< -o $@
$(BUILD)/sd.o: $(SDK)/src/sd.c $(BUILD)/fatfs/ff.h | $(BUILD)
	$(CROSS)gcc $(CFLAGS) -c $< -o $@
$(BUILD)/ff.o: $(BUILD)/fatfs/ff.h
	$(CROSS)gcc $(CFLAGS) -Wno-unused-parameter -c $(BUILD)/fatfs/ff.c -o $@
$(BUILD)/hook.elf: $(OBJS) hook.ld
	$(CROSS)gcc $(CFLAGS) -nostartfiles -T hook.ld -Wl,--gc-sections,-Map,$(BUILD)/hook.map -o $@ $(OBJS) -lc -lgcc
	$(CROSS)objdump -d $@ > $(BUILD)/hook.disasm
	$(CROSS)size $@
$(BUILD)/hook.bin: $(BUILD)/hook.elf
	$(CROSS)objcopy -O binary -j .text -j .rodata -j .data $< $@
	@ls -l $@
$(BUILD)/flash-with-hook.bin: $(BUILD)/hook.bin pack_hook.py $(DUMP)
	rm -f $@ $@.json
	python3 pack_hook.py image $(DUMP) $< $@ > /dev/null
	@python3 -c "import json;r=json.load(open('$@.json'));print('hook',r['hook_bytes'],'bytes; sectors changed',r['changed_sectors'])"
$(BUILD):
	mkdir -p $@
clean:
	rm -rf $(BUILD)
.PHONY: all clean
