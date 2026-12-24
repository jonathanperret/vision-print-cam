# camera-app: the camera's own application in Rust, the stock firmware's functions. RAM image.
#
#   make        build/camera.elf (and build/camera-linked.elf, with the symbols)
#
# ../devices/Makefile without the flash driver (no code of this program reads or writes the flash), with the speaker's C. Never camera.c.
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
BUILD   := $(abspath build)
DUMP    := $(ROOT)/dumps/stock-flash.bin
NAME    := camera

RUST_TC   ?= $(ROOT)/rust-sdk/toolchain
DYLIB     := $(if $(filter Darwin,$(shell uname -s)),dylib,so)
RUST_GCC  ?= $(RUST_TC)/rustc_codegen_gcc
GCCJIT    ?= $(RUST_TC)/gcc-install/lib/libgccjit.$(DYLIB)
TOOLCHAIN ?= $(shell sed -n 's/^channel *= *"\(.*\)"/\1/p' $(RUST_GCC)/rust-toolchain.toml)
BACKEND   ?= $(RUST_GCC)/target/release/librustc_codegen_gcc.$(DYLIB)
TARGET_JSON := $(abspath ../or1k-appotech-none.json)
TARGET_NAME := $(basename $(notdir $(TARGET_JSON)))
PROFILE   ?= release
# absolute: the launcher's Makefile names its targets so
LAUNCHER := $(abspath ../launcher)
KERNEL_NAMES := $(LAUNCHER)/build/kernel-names.ld
RUST_LIB  := target/$(TARGET_NAME)/$(PROFILE)/libvpc_camera_app.a

OPT_SDK  ?= -Os
USB_VID  ?= 0x1908
USB_PID  ?= 0x3319
# The disk under the loader's own id: the USB broker takes it for the SCSI command 0xDA without having to be restarted.
USB_PID_MSC ?= 0x3319
CPU_MHZ  ?= 144

SDK_C   := adc.c audio.c battery.c boot_marks.c buttons.c clock.c debug.c display_st7789.c exception.c gpio.c power.c runtime.c trace.c uart.c watchdog.c \
    sd.c storage.c fatfs_diskio.c
FAT_C   := ff.c ffunicode.c
SDK_S   := clock_pair.S hwmuldiv.S
SDK_OBJS := $(patsubst %.c,$(BUILD)/sdk/%.o,$(SDK_C)) $(patsubst %.S,$(BUILD)/sdk/%.o,$(SDK_S)) $(patsubst %.c,$(BUILD)/fat/%.o,$(FAT_C))
TINYUSB := $(SDK)/third_party/tinyusb/src
TUSB_UNIT := $(BUILD)/tusb/dcd_apx.o $(BUILD)/tusb/usb_tusb.o $(BUILD)/tusb/msc_device.o $(BUILD)/tusb/video_device.o $(BUILD)/tusb/uvc.o $(BUILD)/tusb/uac.o $(BUILD)/tusb/tusb.o $(BUILD)/tusb/tusb_fifo.o $(BUILD)/tusb/usbd.o
RUST_SRCS := $(LAUNCHER)/src/kernel.rs $(LAUNCHER)/src/thumbnail.rs $(wildcard $(LAUNCHER)/kernel/src/*.rs) $(LAUNCHER)/kernel/Cargo.toml $(LAUNCHER)/kernel/kernel.ld $(wildcard src/*.rs ../apx/src/*.rs ../apx/src/jpeg/*.rs ../apx/src/avi/*.rs ../apx/src/keyicon/*.rs ../apx/src/*.S ../apx-sys/src/*.rs) Cargo.toml ../apx/Cargo.toml ../apx-sys/Cargo.toml $(TARGET_JSON)

BUILD_ID := $(shell { cat $(addprefix $(SDK)/src/,$(SDK_C) $(SDK_S) startup.S) $(SDK)/src/tusb/* $(SDK)/include/appotech/*.h $(SDK)/boards/$(BOARD)/* \
    $(addprefix $(SDK)/third_party/fatfs/,$(FAT_C) ff.h ffconf.h diskio.h) \
    $(RUST_SRCS) ../apx/apx.ld Makefile $(DUMP); \
    printf '%s\n' '$(OPT_SDK)' '$(USB_VID)' '$(USB_PID)' '$(CPU_MHZ)'; } | sha256sum | cut -c1-16)

# The flags of all our programs.
COMMON := -mappotech -fno-delayed-branch -fno-pic -ffunction-sections -fdata-sections -fno-common -Wall -Wextra
SDKDEFS := -DAPX_BUILD_ID='"$(BUILD_ID)"' -DAPX_USB_VID=$(USB_VID) -DAPX_USB_PID=$(USB_PID) -DAPX_USB_PID_MSC=$(USB_PID_MSC) -DAPX_USB_FORCE_FULL_SPEED=0 \
    -DAPX_CPU_MHZ=$(CPU_MHZ) -DAPX_SPI_TRACE=0 -DAPX_TRACE_KEEP_WDT=0 -DAPX_LAUNCH_SETTLE_TICKS=0 -DAPX_LAUNCH_TRACE_MODE=0 \
    -DAPX_NO_CACHE_ENABLE=0 -DAPX_USB_ENUM_TIMEOUT_TICKS=0 -DAPX_SPI_TRACE_RING_ONLY=0 -DAPX_LVGL_INSTRUMENT=0 \
    -DAPX_LAUNCH_READS=0 -DAPX_LAUNCH_WDT_STOP=0 '-DAPX_LAUNCH_READ_LIST=0xd800' \
    -DAPX_ADC_SPARSE_POLL=1 -DAPX_USB_TINYUSB=1 -DAPX_USB_MSC=1 -DAPX_USB_UVC=1 -DAPX_USB_UAC=1
SDKINC  := -I$(SDK)/include -I$(SDK)/boards/$(BOARD) -I$(SDK)/third_party/fatfs -I$(SDK)/src/tusb -isystem $(TINYUSB)
SDK_CFLAGS := -g $(OPT_SDK) $(COMMON) -Werror $(SDKINC) $(SDKDEFS)
SDK_LTO_CFLAGS := $(SDK_CFLAGS) -flto -fuse-linker-plugin
APP_CFLAGS := -g -Os -std=gnu11 $(COMMON) -Werror $(SDKINC) -I$(BUILD) -DAPX_BUILD_ID='"$(BUILD_ID)"'

# FatFs with one code page (437, for 8.3 names; long names are Unicode anyway): all of them would be 480 KB of tables.
FAT_CFLAGS := -g $(OPT_SDK) $(COMMON) -Werror $(SDKINC) -DFF_CODE_PAGE=437
$(BUILD)/sdk/storage.o: EXTRA_FILE_CFLAGS := -DFF_CODE_PAGE=437

.DEFAULT_GOAL := all
.PHONY: all clean FORCE
FORCE:
$(BUILD)/buildid.stamp: FORCE | $(BUILD)
	@echo $(BUILD_ID) > $@.tmp; if cmp -s $@.tmp $@; then rm $@.tmp; else mv $@.tmp $@; fi
$(BUILD)/sdk/debug.o $(BUILD)/sdk/trace.o: $(BUILD)/buildid.stamp
all: $(BUILD)/camera.elf

$(BUILD) $(BUILD)/sdk $(BUILD)/tusb $(BUILD)/fat:
	mkdir -p $@

$(BUILD)/sdk/%.o: $(SDK)/src/%.c | $(BUILD)/sdk
	$(CC) $(SDK_LTO_CFLAGS) $(EXTRA_FILE_CFLAGS) -MMD -MP -c $< -o $@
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
# Without LTO as well: apx's usblink.rs takes the place of its empty vendor request callback.
$(BUILD)/tusb/usbd.o: $(TINYUSB)/device/usbd.c | $(BUILD)/tusb
	$(CC) $(SDK_CFLAGS) -Wno-error -MMD -MP -c $< -o $@
# Without LTO: its weak callbacks must stay weak, for apx's (usb.rs) to take their place (as ../devices).
$(BUILD)/tusb/msc_device.o: $(TINYUSB)/class/msc/msc_device.c | $(BUILD)/tusb
	$(CC) $(SDK_CFLAGS) -Wno-error -MMD -MP -c $< -o $@
$(BUILD)/tusb/video_device.o: $(TINYUSB)/class/video/video_device.c | $(BUILD)/tusb
	$(CC) $(SDK_LTO_CFLAGS) -Wno-error -MMD -MP -c $< -o $@
$(BUILD)/libappotech.a: $(SDK_OBJS) $(TUSB_UNIT)
	rm -f $@ && $(AR) rcs $@ $^

# The card launcher's kernel, which starts the programs of the Applications page: built by the launcher's Makefile, carried as data
# (build/kernel.bin, src/apps.rs), its functions' addresses in kernel-names.ld.
$(KERNEL_NAMES): FORCE
	$(MAKE) -C $(LAUNCHER) $(LAUNCHER)/build/kernel.o $(LAUNCHER)/build/kernel-names.ld

# apx's sensor tables (../apx/src/stock_tables.rs) against this camera's dump.
$(BUILD)/tables.stamp: ../apx/tools/gen_tables.py ../apx/src/stock_tables.rs $(DUMP) | $(BUILD)
	python3 ../apx/tools/gen_tables.py --check && touch $@

RUSTFLAGS := -Zcodegen-backend=$(BACKEND) -Cpanic=abort \
    -Cllvm-args=-mappotech -Cllvm-args=-fno-delayed-branch -Cllvm-args=-fno-pic

$(RUST_LIB): $(RUST_SRCS) $(KERNEL_NAMES) $(BUILD)/tables.stamp $(BUILD)/buildid.stamp
	APX_BUILD_ID=$(BUILD_ID) CG_GCCJIT_LIBRARY_PATH=$(GCCJIT) PATH=$(abspath $(dir $(GCCJIT))../bin):$(PREFIX)/bin:$$PATH RUSTFLAGS='$(RUSTFLAGS)' \
	    cargo +$(TOOLCHAIN) build $(if $(filter release,$(PROFILE)),--release) --target $(TARGET_JSON) \
	    -Zbuild-std=core,alloc,compiler_builtins -Zjson-target-spec

$(BUILD)/$(NAME)-linked.elf: $(BUILD)/sdk/startup.o $(RUST_LIB) $(BUILD)/libappotech.a $(KERNEL_NAMES) ../apx/apx.ld
	$(CC) $(SDK_LTO_CFLAGS) -Wl,-u,stdout,-u,sbrk,-u,__mulsi3,-u,__udivsi3,-u,__divsi3,-u,__umodsi3,-u,__modsi3 -nostartfiles -T../apx/apx.ld \
	    -Wl,-e,_start,--gc-sections,--build-id=none,-Map,$(BUILD)/$(NAME).map -o $@ \
	    $(BUILD)/sdk/startup.o $(KERNEL_NAMES) -Wl,--start-group $(RUST_LIB) $(BUILD)/libappotech.a -Wl,--end-group
	$(OBJDUMP) -d $@ > $(BUILD)/$(NAME).disasm
	$(SIZE) $@

# The program: what is kept in Git, put on a memory card and started. The format is described in program_file.py.
$(BUILD)/camera.elf: $(BUILD)/$(NAME)-linked.elf $(ROOT)/tools/program_file.py thumbnail.png
	python3 $(TOOLS)/check_clock_elf.py $< --output $(BUILD)/$(NAME).clock-check.json
	python3 $(ROOT)/tools/program_file.py pack $< $@ --build-id $(BUILD_ID) --thumbnail thumbnail.png

clean:
	rm -rf $(BUILD) target

-include $(wildcard $(BUILD)/sdk/*.d) $(wildcard $(BUILD)/tusb/*.d) $(wildcard $(BUILD)/fat/*.d)
