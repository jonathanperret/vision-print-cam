# printer4: RAM image for printer step 4 on the Vision Print Camera 211646, the first print: a 48-line test pattern (pattern.inc, from
# gen_pattern.py) through a copy of the stock gray print path, then the stock 80-line feed; DOWN feeds 160 lines (printer3's feed). Hard
# limits in printer_stock.h. Build only; see NOTES.md.
#
#   PATH=$PWD/../.venv/bin:$PATH make        build/printer4.elf + build/printer4.manifest.json (same format as the DOOM build)
#   make clean
#
# The SDK sources are compiled from where they are (../appotech-sdk, branch vision-211646), unchanged, with the flags the
# firmware Makefile uses for BOARD=vision-211646. Only the files this image needs are built. Deliberately NOT built:
#   camera.c camera_files.c     the Action Vision path pulses PD0, a motor phase on this board
#   printer*.c photo_prepare.c  the Silvergear's printer: nothing of it is in this image
#   spi.c spi_boot.c spi_overlay.c   the flash driver (erase/program): no flash code in this image
#   sd.c storage*.c fatfs, jpeg*, audio*, microphone*, battery.c   not needed
ROOT    := $(abspath ..)
SDK     := $(ROOT)/appotech-sdk
TOOLS   := $(SDK)/tools
PREFIX  ?= $(SDK)/toolchain/install
CROSS   ?= $(PREFIX)/bin/or1k-appotech-elf-
CC      := $(CROSS)gcc
AR      := $(CROSS)gcc-ar
OBJDUMP := $(CROSS)objdump
SIZE    := $(CROSS)size
BOARD   := vision-211646
BUILD   := build

OPT_SDK  ?= -Os
HEAP_SIZE ?= 12288
USB_VID  ?= 0x1908
USB_PID  ?= 0x3319
CPU_MHZ  ?= 144

SDK_C   := adc.c boot_marks.c buttons.c clock.c debug.c display_st7789.c exception.c gpio.c power.c runtime.c trace.c uart.c watchdog.c
SDK_S   := clock_pair.S hwmuldiv.S
SDK_OBJS := $(patsubst %.c,$(BUILD)/sdk/%.o,$(SDK_C)) $(patsubst %.S,$(BUILD)/sdk/%.o,$(SDK_S))
TINYUSB := $(SDK)/third_party/tinyusb/src
TUSB_UNIT := $(BUILD)/tusb/dcd_apx.o $(BUILD)/tusb/usb_tusb.o $(BUILD)/tusb/msc_disk.o $(BUILD)/tusb/tusb.o $(BUILD)/tusb/tusb_fifo.o $(BUILD)/tusb/usbd.o
APP_SRCS := main.c printer_stock.c stubs.c
APP_OBJS := $(patsubst %.c,$(BUILD)/app/%.o,$(APP_SRCS)) $(BUILD)/app/stock_loops.o

BUILD_ID := $(shell { cat $(addprefix $(SDK)/src/,$(SDK_C) $(SDK_S) startup.S) $(SDK)/src/tusb/* $(SDK)/include/appotech/*.h $(SDK)/boards/$(BOARD)/* \
    $(APP_SRCS) stock_loops.S printer_stock.h font.inc pattern.inc gen_pattern.py printer4.ld Makefile; printf '%s\n' '$(OPT_SDK)' '$(HEAP_SIZE)' '$(USB_VID)' '$(USB_PID)' '$(CPU_MHZ)' '$(EXTRA_CFLAGS)'; } | shasum -a 256 | cut -c1-16)

# Same as the firmware Makefile (COMMON, SDKDEFS, SDKINC, SDK_CFLAGS, SDK_LTO_CFLAGS, LTO_PLACED) for this board.
COMMON := -mappotech -fno-delayed-branch -fno-pic -ffunction-sections -fdata-sections -fno-common -Wall -Wextra
SDKDEFS := -DAPX_BUILD_ID='"$(BUILD_ID)"' -DAPX_USB_VID=$(USB_VID) -DAPX_USB_PID=$(USB_PID) -DAPX_USB_FORCE_FULL_SPEED=0 \
    -DAPX_CPU_MHZ=$(CPU_MHZ) -DAPX_SPI_TRACE=0 -DAPX_TRACE_KEEP_WDT=0 -DAPX_LAUNCH_SETTLE_TICKS=0 -DAPX_LAUNCH_TRACE_MODE=0 \
    -DAPX_NO_CACHE_ENABLE=0 -DAPX_USB_ENUM_TIMEOUT_TICKS=0 -DAPX_SPI_TRACE_RING_ONLY=0 -DAPX_LVGL_INSTRUMENT=0 \
    -DAPX_LAUNCH_READS=0 -DAPX_LAUNCH_WDT_STOP=0 '-DAPX_LAUNCH_READ_LIST=0xd800' \
    -DAPX_USB_TINYUSB=1 -DAPX_USB_MSC=0 -DAPX_USB_UVC=0 -DAPX_USB_UAC=0
SDKINC  := -I$(SDK)/include -I$(SDK)/boards/$(BOARD) -I$(SDK)/third_party/fatfs -I$(SDK)/src/tusb -isystem $(TINYUSB)
SDK_CFLAGS := -g $(OPT_SDK) $(COMMON) -Werror $(SDKINC) $(SDKDEFS)
SDK_LTO_CFLAGS := $(SDK_CFLAGS) -flto -fuse-linker-plugin
LTO_PLACED_OBJS := $(BUILD)/sdk/uart.o $(BUILD)/sdk/adc.o
EXTRA_CFLAGS ?=
APP_CFLAGS := -g -Os -std=gnu11 $(COMMON) -Werror $(SDKINC) -DAPX_BUILD_ID='"$(BUILD_ID)"' $(EXTRA_CFLAGS)

.DEFAULT_GOAL := all
.PHONY: all clean FORCE
FORCE:
$(BUILD)/buildid.stamp: FORCE | $(BUILD)
	@echo $(BUILD_ID) > $@.tmp; if cmp -s $@.tmp $@; then rm $@.tmp; else mv $@.tmp $@; fi
$(BUILD)/sdk/debug.o $(BUILD)/sdk/trace.o $(BUILD)/app/main.o: $(BUILD)/buildid.stamp
all: $(BUILD)/printer4.manifest.json

$(BUILD) $(BUILD)/sdk $(BUILD)/app $(BUILD)/tusb:
	mkdir -p $@

$(BUILD)/sdk/%.o: $(SDK)/src/%.c | $(BUILD)/sdk
	$(CC) $(if $(filter $@,$(LTO_PLACED_OBJS)),$(SDK_CFLAGS),$(SDK_LTO_CFLAGS)) -MMD -MP -c $< -o $@
$(BUILD)/sdk/%.o: $(SDK)/src/%.S | $(BUILD)/sdk
	$(CC) $(SDK_CFLAGS) -c $< -o $@
$(BUILD)/tusb/%.o: $(SDK)/src/tusb/%.c | $(BUILD)/tusb
	$(CC) $(SDK_LTO_CFLAGS) -MMD -MP -c $< -o $@
$(BUILD)/tusb/tusb.o: $(TINYUSB)/tusb.c | $(BUILD)/tusb
	$(CC) $(SDK_LTO_CFLAGS) -Wno-error -MMD -MP -c $< -o $@
$(BUILD)/tusb/tusb_fifo.o: $(TINYUSB)/common/tusb_fifo.c | $(BUILD)/tusb
	$(CC) $(SDK_LTO_CFLAGS) -Wno-error -MMD -MP -c $< -o $@
$(BUILD)/tusb/usbd.o: $(TINYUSB)/device/usbd.c | $(BUILD)/tusb
	$(CC) $(SDK_LTO_CFLAGS) -Wno-error -MMD -MP -c $< -o $@
$(BUILD)/sdk/usb_all.o: $(TUSB_UNIT) | $(BUILD)/sdk
	$(CC) $(SDK_LTO_CFLAGS) -r -nostdlib -nostartfiles -flinker-output=nolto-rel -o $@ $^
$(BUILD)/libappotech.a: $(SDK_OBJS) $(BUILD)/sdk/usb_all.o
	rm -f $@ && $(AR) rcs $@ $^

# This program: not LTO, so that its functions stay recognisable in the disassembly (check_disasm.py).
pattern.inc: gen_pattern.py font.inc
	python3 gen_pattern.py

$(BUILD)/app/%.o: %.c printer_stock.h font.inc pattern.inc | $(BUILD)/app
	$(CC) $(APP_CFLAGS) -MMD -MP -c $< -o $@

$(BUILD)/app/stock_loops.o: stock_loops.S | $(BUILD)/app
	$(CC) -g $(COMMON) -c $< -o $@

$(BUILD)/printer4.elf: $(BUILD)/sdk/startup.o $(APP_OBJS) $(BUILD)/libappotech.a printer4.ld
	$(CC) $(SDK_LTO_CFLAGS) -Wl,-u,stdout,-u,sbrk,-u,__mulsi3,-u,__udivsi3,-u,__divsi3,-u,__umodsi3,-u,__modsi3 -nostartfiles -Tprinter4.ld \
	    -Wl,-e,_start,--gc-sections,--build-id=none,--defsym=APX_HEAP_SIZE=$(HEAP_SIZE),-Map,$(BUILD)/printer4.map -o $@ \
	    $(BUILD)/sdk/startup.o $(APP_OBJS) -Wl,--start-group $(BUILD)/libappotech.a -Wl,--end-group
	$(OBJDUMP) -d $@ > $(BUILD)/printer4.disasm
	$(SIZE) $@

# The reference project's own checks and manifest writer, run from where they are.
$(BUILD)/printer4.manifest.json: $(BUILD)/printer4.elf
	python3 $(TOOLS)/check_clock_elf.py $< --output $(BUILD)/printer4.clock-check.json
	python3 $(TOOLS)/manifest.py $< --prefix "$(PREFIX)" --build-id $(BUILD_ID) --vid $(USB_VID) --pid $(USB_PID) \
	    --opt=$(OPT_SDK) --lto=1 --heap $(HEAP_SIZE) --full-speed 0 --cpu-mhz $(CPU_MHZ) --board $(BOARD)

clean:
	rm -rf $(BUILD)

-include $(wildcard $(BUILD)/sdk/*.d) $(wildcard $(BUILD)/app/*.d) $(wildcard $(BUILD)/tusb/*.d)
