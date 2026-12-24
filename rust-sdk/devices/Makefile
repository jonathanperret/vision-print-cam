# devices: the four devices of the Vision Print Camera 211646 from Rust (sensors, printer, memory card, flash read-only). RAM image.
#
#   make        build/devices.elf (and build/devices-linked.elf, with the symbols)
#
# ../pd1000/Makefile's, with the C behind apx's features flash and card. To use one of them in a program of your own, take
# the lines marked with its name. The sensors and the printer are Rust, in apx. Deliberately NOT built: camera.c and
# camera_files.c (the Action Vision path pulses PD0, a motor phase on this board), the Silvergear printer, JPEG, microphone, battery.
#
# spi.c and storage.c also answer commands of the USB debug link: erase and program the flash, write raw sectors, format the card. Their
# entry points are renamed here, so that the link's own weak "unsupported" answers stay in place and the linker drops the code; the build
# fails if any of it is in the image (the check after the link).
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
NAME    ?= devices
# NAME=media: the media test program (src/media.rs), built beside it in build/media.
BUILD   := $(abspath build$(if $(filter media,$(NAME)),/media))
TARGET_DIR := target$(if $(filter media,$(NAME)),/media)
DUMP    := $(ROOT)/dumps/stock-flash.bin

RUST_TC   ?= $(ROOT)/rust-sdk/toolchain
DYLIB     := $(if $(filter Darwin,$(shell uname -s)),dylib,so)
RUST_GCC  ?= $(RUST_TC)/rustc_codegen_gcc
GCCJIT    ?= $(RUST_TC)/gcc-install/lib/libgccjit.$(DYLIB)
TOOLCHAIN ?= $(shell sed -n 's/^channel *= *"\(.*\)"/\1/p' $(RUST_GCC)/rust-toolchain.toml)
BACKEND   ?= $(RUST_GCC)/target/release/librustc_codegen_gcc.$(DYLIB)
TARGET_JSON := $(abspath ../or1k-appotech-none.json)
TARGET_NAME := $(basename $(notdir $(TARGET_JSON)))
PROFILE   ?= release
RUST_LIB  := $(TARGET_DIR)/$(TARGET_NAME)/$(PROFILE)/libvpc_devices.a

OPT_SDK  ?= -Os
HEAP_SIZE ?= 32768
USB_VID  ?= 0x1908
USB_PID  ?= 0x3319
CPU_MHZ  ?= 144

SDK_C   := adc.c audio.c boot_marks.c buttons.c clock.c debug.c display_st7789.c exception.c gpio.c power.c runtime.c trace.c uart.c watchdog.c \
    spi.c \
    sd.c storage.c fatfs_diskio.c
#   ^ flash      ^ card
FAT_C   := ff.c ffunicode.c
SDK_S   := clock_pair.S hwmuldiv.S
SDK_OBJS := $(patsubst %.c,$(BUILD)/sdk/%.o,$(SDK_C)) $(patsubst %.S,$(BUILD)/sdk/%.o,$(SDK_S)) $(patsubst %.c,$(BUILD)/fat/%.o,$(FAT_C))
TINYUSB := $(SDK)/third_party/tinyusb/src
TUSB_UNIT := $(BUILD)/tusb/dcd_apx.o $(BUILD)/tusb/usb_tusb.o $(BUILD)/tusb/msc_device.o $(BUILD)/tusb/video_device.o $(BUILD)/tusb/uvc.o $(BUILD)/tusb/uac.o $(BUILD)/tusb/tusb.o $(BUILD)/tusb/tusb_fifo.o $(BUILD)/tusb/usbd.o
# The media image has the debug link only, as before the USB disk and the webcam: with their classes it does not fit in EXTRA_RAM.
USB_CLASSES := 1
ifeq ($(NAME),media)
USB_CLASSES := 0
TUSB_UNIT := $(filter-out %/msc_device.o %/video_device.o %/uvc.o %/uac.o,$(TUSB_UNIT)) $(BUILD)/tusb/msc_disk.o
endif
RUST_SRCS := $(wildcard src/*.rs ../apx/src/*.rs ../apx/src/jpeg/*.rs ../apx/src/avi/*.rs ../apx/src/*.S ../apx-sys/src/*.rs) ../launcher/kernel/src/record.rs Cargo.toml ../apx/Cargo.toml ../apx-sys/Cargo.toml $(TARGET_JSON)

BUILD_ID := $(shell { cat $(addprefix $(SDK)/src/,$(SDK_C) $(SDK_S) startup.S) $(SDK)/src/tusb/* $(SDK)/include/appotech/*.h $(SDK)/boards/$(BOARD)/* \
    $(addprefix $(SDK)/third_party/fatfs/,$(FAT_C) ff.h ffconf.h diskio.h) \
    $(RUST_SRCS) devices.ld ../apx/apx.ld Makefile $(DUMP); \
    printf '%s\n' '$(NAME)' '$(OPT_SDK)' '$(HEAP_SIZE)' '$(USB_VID)' '$(USB_PID)' '$(CPU_MHZ)'; } | sha256sum | cut -c1-16)

# The flags of all our programs.
COMMON := -mappotech -fno-delayed-branch -fno-pic -ffunction-sections -fdata-sections -fno-common -Wall -Wextra
SDKDEFS := -DAPX_BUILD_ID='"$(BUILD_ID)"' -DAPX_USB_VID=$(USB_VID) -DAPX_USB_PID=$(USB_PID) -DAPX_USB_FORCE_FULL_SPEED=0 \
    -DAPX_CPU_MHZ=$(CPU_MHZ) -DAPX_SPI_TRACE=0 -DAPX_TRACE_KEEP_WDT=0 -DAPX_LAUNCH_SETTLE_TICKS=0 -DAPX_LAUNCH_TRACE_MODE=0 \
    -DAPX_NO_CACHE_ENABLE=0 -DAPX_USB_ENUM_TIMEOUT_TICKS=0 -DAPX_SPI_TRACE_RING_ONLY=0 -DAPX_LVGL_INSTRUMENT=0 \
    -DAPX_LAUNCH_READS=0 -DAPX_LAUNCH_WDT_STOP=0 '-DAPX_LAUNCH_READ_LIST=0xd800' \
    -DAPX_USB_TINYUSB=1 -DAPX_USB_MSC=$(USB_CLASSES) -DAPX_USB_UVC=$(USB_CLASSES) -DAPX_USB_UAC=$(USB_CLASSES) -DAPX_DCD_DIAG
SDKINC  := -I$(SDK)/include -I$(SDK)/boards/$(BOARD) -I$(SDK)/third_party/fatfs -I$(SDK)/src/tusb -isystem $(TINYUSB)
SDK_CFLAGS := -g $(OPT_SDK) $(COMMON) -Werror $(SDKINC) $(SDKDEFS)
SDK_LTO_CFLAGS := $(SDK_CFLAGS) -flto -fuse-linker-plugin
LTO_PLACED_OBJS := $(BUILD)/sdk/uart.o $(BUILD)/sdk/adc.o $(BUILD)/sdk/spi.o $(BUILD)/sdk/sd.o $(BUILD)/sdk/storage.o $(BUILD)/sdk/fatfs_diskio.o
APP_CFLAGS := -g -Os -std=gnu11 $(COMMON) -Werror $(SDKINC) -I$(BUILD) -DAPX_BUILD_ID='"$(BUILD_ID)"'

# FatFs with one code page (437, for 8.3 names; long names are Unicode anyway): all of them would be 480 KB of tables.
FAT_CFLAGS := -g $(OPT_SDK) $(COMMON) -Werror $(SDKINC) -DFF_CODE_PAGE=437
$(BUILD)/sdk/spi.o: EXTRA_FILE_CFLAGS := -Dapx_spi_command=vpc_dropped_spi_command
$(BUILD)/sdk/storage.o: EXTRA_FILE_CFLAGS := -Dapx_storage_command=vpc_dropped_storage_command -DFF_CODE_PAGE=437
# What must not be in the image: whatever writes the flash, formats the card, or drives the other boards' sensors and printer.
FORBIDDEN_SYMBOLS := apx_spi_program|apx_spi_erase_sector|vpc_dropped_.*|apx_storage_format|f_mkfs|apx_camera_(init|start).*|apx_printer_print.*

.DEFAULT_GOAL := all
.PHONY: all clean FORCE
FORCE:
$(BUILD)/buildid.stamp: FORCE | $(BUILD)
	@echo $(BUILD_ID) > $@.tmp; if cmp -s $@.tmp $@; then rm $@.tmp; else mv $@.tmp $@; fi
$(BUILD)/sdk/debug.o $(BUILD)/sdk/trace.o: $(BUILD)/buildid.stamp
all: $(BUILD)/$(NAME).elf

$(BUILD) $(BUILD)/sdk $(BUILD)/tusb $(BUILD)/fat:
	mkdir -p $@

$(BUILD)/sdk/%.o: $(SDK)/src/%.c | $(BUILD)/sdk
	$(CC) $(if $(filter $@,$(LTO_PLACED_OBJS)),$(SDK_CFLAGS),$(SDK_LTO_CFLAGS)) $(EXTRA_FILE_CFLAGS) -MMD -MP -c $< -o $@
$(BUILD)/sdk/%.o: $(SDK)/src/%.S | $(BUILD)/sdk
	$(CC) $(SDK_CFLAGS) -c $< -o $@
$(BUILD)/fat/%.o: $(SDK)/third_party/fatfs/%.c | $(BUILD)/fat
	$(CC) $(FAT_CFLAGS) -MMD -MP -c $< -o $@
$(BUILD)/tusb/%.o: $(SDK)/src/tusb/%.c | $(BUILD)/tusb
	$(CC) $(SDK_LTO_CFLAGS) -MMD -MP -c $< -o $@
$(BUILD)/tusb/tusb.o: $(TINYUSB)/tusb.c | $(BUILD)/tusb
	$(CC) $(SDK_LTO_CFLAGS) -Wno-error -MMD -MP -c $< -o $@
$(BUILD)/tusb/tusb_fifo.o: $(TINYUSB)/common/tusb_fifo.c | $(BUILD)/tusb
	$(CC) $(SDK_LTO_CFLAGS) -Wno-error -MMD -MP -c $< -o $@
$(BUILD)/tusb/usbd.o: $(TINYUSB)/device/usbd.c | $(BUILD)/tusb
	$(CC) $(SDK_LTO_CFLAGS) -Wno-error -MMD -MP -c $< -o $@
# Without LTO: its weak callbacks must stay weak, for apx's (usb.rs) to take their place.
$(BUILD)/tusb/msc_device.o: $(TINYUSB)/class/msc/msc_device.c | $(BUILD)/tusb
	$(CC) $(SDK_CFLAGS) -Wno-error -MMD -MP -c $< -o $@
$(BUILD)/tusb/video_device.o: $(TINYUSB)/class/video/video_device.c | $(BUILD)/tusb
	$(CC) $(SDK_LTO_CFLAGS) -Wno-error -MMD -MP -c $< -o $@
$(BUILD)/sdk/usb_all.o: $(TUSB_UNIT) | $(BUILD)/sdk
	$(CC) $(SDK_LTO_CFLAGS) -r -nostdlib -nostartfiles -flinker-output=nolto-rel -o $@ $^
$(BUILD)/libappotech.a: $(SDK_OBJS) $(BUILD)/sdk/usb_all.o
	rm -f $@ && $(AR) rcs $@ $^

# apx's sensor tables (../apx/src/stock_tables.rs) against this camera's dump.
$(BUILD)/tables.stamp: ../apx/tools/gen_tables.py ../apx/src/stock_tables.rs $(DUMP) | $(BUILD)
	python3 ../apx/tools/gen_tables.py --check && touch $@

RUSTFLAGS := -Zcodegen-backend=$(BACKEND) -Cpanic=abort \
    -Cllvm-args=-mappotech -Cllvm-args=-fno-delayed-branch -Cllvm-args=-fno-pic

$(RUST_LIB): $(RUST_SRCS) $(BUILD)/tables.stamp $(BUILD)/buildid.stamp
	APX_BUILD_ID=$(BUILD_ID) CG_GCCJIT_LIBRARY_PATH=$(GCCJIT) PATH=$(abspath $(dir $(GCCJIT))../bin):$(PREFIX)/bin:$$PATH RUSTFLAGS='$(RUSTFLAGS)' \
	    cargo +$(TOOLCHAIN) build $(if $(filter release,$(PROFILE)),--release) --target $(TARGET_JSON) --target-dir $(TARGET_DIR) $(if $(filter media,$(NAME)),--features media) \
	    -Zbuild-std=core,alloc,compiler_builtins -Zjson-target-spec

$(BUILD)/$(NAME)-linked.elf: $(BUILD)/sdk/startup.o $(RUST_LIB) $(BUILD)/libappotech.a devices.ld ../apx/apx.ld
	$(CC) $(SDK_LTO_CFLAGS) -Wl,-u,stdout,-u,sbrk,-u,__mulsi3,-u,__udivsi3,-u,__divsi3,-u,__umodsi3,-u,__modsi3 -nostartfiles -Wl,--defsym=APX_HEAP_SIZE=$(HEAP_SIZE) -Tdevices.ld \
	    -Wl,-e,_start,--gc-sections,--build-id=none,-Map,$(BUILD)/$(NAME).map -o $@ \
	    $(BUILD)/sdk/startup.o -Wl,--start-group $(RUST_LIB) $(BUILD)/libappotech.a -Wl,--end-group
	@if $(CROSS)nm $@ | grep -wE '$(FORBIDDEN_SYMBOLS)'; then echo '$@: contains code it must not (see the top of the Makefile)' >&2; rm -f $@; exit 1; fi
	$(OBJDUMP) -d $@ > $(BUILD)/$(NAME).disasm
	$(SIZE) $@

# The program: what is kept in Git, put on a memory card and started. The format is described in program_file.py.
$(BUILD)/$(NAME).elf: $(BUILD)/$(NAME)-linked.elf $(ROOT)/tools/program_file.py
	python3 $(TOOLS)/check_clock_elf.py $< --output $(BUILD)/$(NAME).clock-check.json
	python3 $(ROOT)/tools/program_file.py pack $< $@ --build-id $(BUILD_ID)

clean:
	rm -rf build target

-include $(wildcard $(BUILD)/sdk/*.d) $(wildcard $(BUILD)/tusb/*.d) $(wildcard $(BUILD)/fat/*.d)
