# preview: RAM image that shows the live picture of the image sensors of the Vision Print Camera 211646. Build only.
# Same approach as sensorid/Makefile, which this is a copy of.
#
#   PATH=$PWD/../../.venv/bin:$PATH make        build/preview.elf + build/preview.manifest.json (same format as the DOOM build)
#   make clean
#
# The SDK sources are compiled from where they are (../../appotech-sdk, branch vision-211646), unchanged, with the flags the firmware
# Makefile uses for BOARD=vision-211646.
# Only the files this image needs are built. Deliberately NOT built:
#   camera.c camera_files.c     the Action Vision path pulses PD0, a motor phase on this board (capture_stock.c replaces it)
#   printer*.c photo_prepare.c  the Silvergear's printer
#   spi.c spi_boot.c spi_overlay.c   the flash driver (erase/program): no flash code in this image
#   sd.c storage*.c fatfs, jpeg*, audio*, microphone*, battery.c   not needed
ROOT    := $(abspath ../..)
SDK     := $(ROOT)/appotech-sdk
TOOLS   := $(SDK)/tools
PREFIX  ?= $(SDK)/toolchain/install
CROSS   ?= $(PREFIX)/bin/or1k-appotech-elf-
CC      := $(CROSS)gcc
AR      := $(CROSS)gcc-ar
OBJDUMP := $(CROSS)objdump
SIZE    := $(CROSS)size
BOARD   := vision-211646
BUILD   ?= build
DUMP    := $(ROOT)/dumps/stock-flash.bin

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
APP_SRCS := main.c sensor_stock.c capture_stock.c stubs.c
APP_OBJS := $(patsubst %.c,$(BUILD)/app/%.o,$(APP_SRCS))

BUILD_ID := $(shell { cat $(addprefix $(SDK)/src/,$(SDK_C) $(SDK_S) startup.S) $(SDK)/src/tusb/* $(SDK)/include/appotech/*.h $(SDK)/boards/$(BOARD)/* \
    $(APP_SRCS) sensor_stock.h capture_stock.h font.inc preview.ld Makefile gen_tables.py $(DUMP); printf '%s\n' '$(OPT_SDK)' '$(HEAP_SIZE)' '$(USB_VID)' '$(USB_PID)' '$(CPU_MHZ)' '$(EXTRA_CFLAGS)'; } | shasum -a 256 | cut -c1-16)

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
APP_CFLAGS := -g -Os -std=gnu11 $(COMMON) -Werror $(SDKINC) -I$(BUILD) -DAPX_BUILD_ID='"$(BUILD_ID)"' $(EXTRA_CFLAGS)

.DEFAULT_GOAL := all
.PHONY: all clean FORCE
FORCE:
$(BUILD)/buildid.stamp: FORCE | $(BUILD)
	@echo $(BUILD_ID) > $@.tmp; if cmp -s $@.tmp $@; then rm $@.tmp; else mv $@.tmp $@; fi
$(BUILD)/sdk/debug.o $(BUILD)/sdk/trace.o $(BUILD)/app/main.o: $(BUILD)/buildid.stamp
all: $(BUILD)/preview.manifest.json $(BUILD)/PREVIEW.APX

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
# The ID 39 register table, its config and the scaler filter, cut out of this camera's dump and checked (gen_tables.py).
$(BUILD)/stock_tables.inc: gen_tables.py $(DUMP) | $(BUILD)
	python3 gen_tables.py $(DUMP) $@
$(BUILD)/app/%.o: %.c sensor_stock.h capture_stock.h font.inc $(BUILD)/stock_tables.inc | $(BUILD)/app
	$(CC) $(APP_CFLAGS) -MMD -MP -c $< -o $@

$(BUILD)/preview.elf: $(BUILD)/sdk/startup.o $(APP_OBJS) $(BUILD)/libappotech.a preview.ld
	$(CC) $(SDK_LTO_CFLAGS) -Wl,-u,stdout,-u,sbrk,-u,__mulsi3,-u,__udivsi3,-u,__divsi3,-u,__umodsi3,-u,__modsi3 -nostartfiles -Tpreview.ld \
	    -Wl,-e,_start,--gc-sections,--build-id=none,--defsym=APX_HEAP_SIZE=$(HEAP_SIZE),-Map,$(BUILD)/preview.map -o $@ \
	    $(BUILD)/sdk/startup.o $(APP_OBJS) -Wl,--start-group $(BUILD)/libappotech.a -Wl,--end-group
	$(OBJDUMP) -d $@ > $(BUILD)/preview.disasm
	$(SIZE) $@

# The reference project's own checks and manifest writer, run from where they are.
$(BUILD)/preview.manifest.json: $(BUILD)/preview.elf
	python3 $(TOOLS)/check_clock_elf.py $< --output $(BUILD)/preview.clock-check.json
	python3 $(TOOLS)/manifest.py $< --prefix "$(PREFIX)" --build-id $(BUILD_ID) --vid $(USB_VID) --pid $(USB_PID) \
	    --opt=$(OPT_SDK) --lto=1 --heap $(HEAP_SIZE) --full-speed 0 --cpu-mhz $(CPU_MHZ) --board $(BOARD)

# The same image as one file for the memory card (../../sdboot).
$(BUILD)/PREVIEW.APX: $(BUILD)/preview.manifest.json
	python3 $(TOOLS)/pack_app.py $< --output $@

clean:
	rm -rf $(BUILD)

-include $(wildcard $(BUILD)/sdk/*.d) $(wildcard $(BUILD)/app/*.d) $(wildcard $(BUILD)/tusb/*.d)
