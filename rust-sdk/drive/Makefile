# drive: "Sunday Drive", a quiet drive through a small town, for the Vision Print Camera 211646. RAM image.
#
#   make        build/drive.elf + build/drive.manifest.json (same format as the other images)
#   make app    build/DRIVE.APX, for /APPS on a memory card (../../sdboot)
#   make test   the tests of core/ on this machine
#
# ../demo/Makefile's: the SDK of the DOOM submodule, whose speaker driver plays without gaps. Beside it, for the postcard only, printer5's
# printer files, compiled from where they are, unchanged (../devices/Makefile's rules). Not built: sensors, flash driver, SD, FatFs, the
# other boards' camera and printer.
ROOT    := $(abspath ../..)
FW      := $(ROOT)/Action_Digital_Kids_Camera_DOOM/firmware
SDK     := $(FW)/sdk
P5      := $(ROOT)/printer5
DUMP    := $(ROOT)/dumps/stock-flash.bin
TOOLS   := $(ROOT)/Action_Digital_Kids_Camera_DOOM/tools
PREFIX  ?= $(ROOT)/appotech-sdk/toolchain/install
CROSS   ?= $(PREFIX)/bin/or1k-appotech-elf-
CC      := $(CROSS)gcc
AR      := $(CROSS)gcc-ar
OBJDUMP := $(CROSS)objdump
SIZE    := $(CROSS)size
BOARD   := vision-211646
BUILD   := $(abspath build)

# The Rust side.
# Default: the toolchain unpacked into rust-sdk/toolchain (rust-sdk/REPORT.md, "Using the macOS toolchain built by the workflow").
RUST_TC   ?= $(ROOT)/rust-sdk/toolchain
DYLIB     := $(if $(filter Darwin,$(shell uname -s)),dylib,so)
RUST_GCC  ?= $(RUST_TC)/rustc_codegen_gcc
GCCJIT    ?= $(RUST_TC)/gcc-install/lib/libgccjit.$(DYLIB)
TOOLCHAIN ?= $(shell sed -n 's/^channel *= *"\(.*\)"/\1/p' $(RUST_GCC)/rust-toolchain.toml)
BACKEND   ?= $(RUST_GCC)/target/release/librustc_codegen_gcc.$(DYLIB)
TARGET_JSON := $(abspath ../or1k-appotech-none.json)
TARGET_NAME := $(basename $(notdir $(TARGET_JSON)))
PROFILE   ?= release
RUST_LIB  := target/$(TARGET_NAME)/$(PROFILE)/libvpc_drive.a

OPT_SDK  ?= -Os
HEAP_SIZE ?= 49152
USB_VID  ?= 0x1908
USB_PID  ?= 0x3319
CPU_MHZ  ?= 144

SDK_C   := adc.c audio.c boot_marks.c buttons.c clock.c debug.c display_st7789.c exception.c gpio.c power.c runtime.c trace.c uart.c watchdog.c
SDK_S   := clock_pair.S hwmuldiv.S
SDK_OBJS := $(patsubst %.c,$(BUILD)/sdk/%.o,$(SDK_C)) $(patsubst %.S,$(BUILD)/sdk/%.o,$(SDK_S))
TINYUSB := $(SDK)/third_party/tinyusb/src
TUSB_UNIT := $(BUILD)/tusb/dcd_apx.o $(BUILD)/tusb/usb_tusb.o $(BUILD)/tusb/msc_disk.o $(BUILD)/tusb/tusb.o $(BUILD)/tusb/tusb_fifo.o $(BUILD)/tusb/usbd.o
P5_C    := printer_stock.c photo.c
P5_OBJS := $(patsubst %.c,$(BUILD)/p5/%.o,$(P5_C)) $(BUILD)/p5/stock_loops.o
RUST_SRCS := $(wildcard src/*.rs core/src/*.rs ../apx/src/*.rs ../apx-sys/src/*.rs) Cargo.toml core/Cargo.toml ../apx/Cargo.toml ../apx-sys/Cargo.toml $(TARGET_JSON)

BUILD_ID := $(shell { cat $(addprefix $(SDK)/src/,$(SDK_C) $(SDK_S) startup.S) $(SDK)/src/tusb/* $(SDK)/include/appotech/*.h $(SDK)/boards/$(BOARD)/* \
    $(addprefix $(P5)/,$(P5_C) stock_loops.S photo.h printer_stock.h sensor_stock.h capture_stock.h gen_tables.py) \
    $(RUST_SRCS) drive.ld Makefile $(DUMP); printf '%s\n' '$(OPT_SDK)' '$(HEAP_SIZE)' '$(USB_VID)' '$(USB_PID)' '$(CPU_MHZ)'; } | sha256sum | cut -c1-16)

# Same as the firmware Makefile (COMMON, SDKDEFS, SDKINC, SDK_CFLAGS, SDK_LTO_CFLAGS, LTO_PLACED) for this board.
COMMON := -mappotech -fno-delayed-branch -fno-pic -ffunction-sections -fdata-sections -fno-common -Wall -Wextra
SDKDEFS := -DAPX_NO_STORAGE_COMMAND -DAPX_BUILD_ID='"$(BUILD_ID)"' -DAPX_USB_VID=$(USB_VID) -DAPX_USB_PID=$(USB_PID) -DAPX_USB_FORCE_FULL_SPEED=0 \
    -DAPX_CPU_MHZ=$(CPU_MHZ) -DAPX_SPI_TRACE=0 -DAPX_TRACE_KEEP_WDT=0 -DAPX_LAUNCH_SETTLE_TICKS=0 -DAPX_LAUNCH_TRACE_MODE=0 \
    -DAPX_NO_CACHE_ENABLE=0 -DAPX_USB_ENUM_TIMEOUT_TICKS=0 -DAPX_SPI_TRACE_RING_ONLY=0 -DAPX_LVGL_INSTRUMENT=0 \
    -DAPX_LAUNCH_READS=0 -DAPX_LAUNCH_WDT_STOP=0 '-DAPX_LAUNCH_READ_LIST=0xd800' \
    -DAPX_USB_TINYUSB=1 -DAPX_USB_MSC=0 -DAPX_USB_UVC=0 -DAPX_USB_UAC=0 \
    -DAPX_ADC_SPARSE_POLL=1
SDKINC  := -I$(SDK)/include -I$(SDK)/boards/$(BOARD) -I$(SDK)/third_party/fatfs -I$(SDK)/src/tusb -isystem $(TINYUSB)
SDK_CFLAGS := -g $(OPT_SDK) $(COMMON) -Werror $(SDKINC) $(SDKDEFS)
SDK_LTO_CFLAGS := $(SDK_CFLAGS) -flto -fuse-linker-plugin
APP_CFLAGS := -g -Os -std=gnu11 $(COMMON) -Werror $(SDKINC) -I$(BUILD) -DAPX_BUILD_ID='"$(BUILD_ID)"'
FORBIDDEN_SYMBOLS := apx_spi_program|apx_spi_erase_sector|apx_storage_format|f_mkfs|apx_camera_(init|start).*|apx_printer_print.*|sst_.*init.*
LTO_PLACED_OBJS := $(BUILD)/sdk/uart.o $(BUILD)/sdk/adc.o $(BUILD)/sdk/audio.o

.DEFAULT_GOAL := all
.PHONY: all app test clean FORCE
FORCE:
$(BUILD)/buildid.stamp: FORCE | $(BUILD)
	@echo $(BUILD_ID) > $@.tmp; if cmp -s $@.tmp $@; then rm $@.tmp; else mv $@.tmp $@; fi
$(BUILD)/sdk/debug.o $(BUILD)/sdk/trace.o: $(BUILD)/buildid.stamp
all: $(BUILD)/drive.manifest.json

$(BUILD) $(BUILD)/sdk $(BUILD)/tusb $(BUILD)/p5:
	mkdir -p $@

$(BUILD)/stock_tables.inc: $(P5)/gen_tables.py $(DUMP) | $(BUILD)
	python3 $(P5)/gen_tables.py $(DUMP) $@
$(BUILD)/p5/%.o: $(P5)/%.c $(P5)/printer_stock.h $(P5)/sensor_stock.h $(P5)/capture_stock.h $(P5)/photo.h $(BUILD)/stock_tables.inc | $(BUILD)/p5
	$(CC) $(APP_CFLAGS) -MMD -MP -c $< -o $@
$(BUILD)/p5/stock_loops.o: $(P5)/stock_loops.S | $(BUILD)/p5
	$(CC) -g $(COMMON) -c $< -o $@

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

# -Cllvm-args is how rustc_codegen_gcc takes GCC options: the same machine options as the C side.
RUSTFLAGS := -Zcodegen-backend=$(BACKEND) -Cpanic=abort \
    -Cllvm-args=-mappotech -Cllvm-args=-fno-delayed-branch -Cllvm-args=-fno-pic

$(RUST_LIB): $(RUST_SRCS)
	APX_BUILD_ID=$(BUILD_ID) CG_GCCJIT_LIBRARY_PATH=$(GCCJIT) PATH=$(abspath $(dir $(GCCJIT))../bin):$(PREFIX)/bin:$$PATH RUSTFLAGS='$(RUSTFLAGS)' \
	    cargo +$(TOOLCHAIN) build $(if $(filter release,$(PROFILE)),--release) --target $(TARGET_JSON) \
	    -Zbuild-std=core,alloc,compiler_builtins -Zjson-target-spec

# sensorid's link line, with the Rust library in the place of the C program's objects.
$(BUILD)/drive.elf: $(BUILD)/sdk/startup.o $(P5_OBJS) $(RUST_LIB) $(BUILD)/libappotech.a drive.ld
	$(CC) $(SDK_LTO_CFLAGS) -Wl,-u,stdout,-u,sbrk,-u,__mulsi3,-u,__udivsi3,-u,__divsi3,-u,__umodsi3,-u,__modsi3 -nostartfiles -Tdrive.ld \
	    -Wl,-e,_start,--gc-sections,--build-id=none,--defsym=APX_HEAP_SIZE=$(HEAP_SIZE),-Map,$(BUILD)/drive.map -o $@ \
	    $(BUILD)/sdk/startup.o $(P5_OBJS) -Wl,--start-group $(RUST_LIB) $(BUILD)/libappotech.a -Wl,--end-group
	@if $(CROSS)nm $@ | grep -wE '$(FORBIDDEN_SYMBOLS)'; then echo '$@: contains code it must not' >&2; rm -f $@; exit 1; fi
	@python3 tools/hide_home.py $@
	$(OBJDUMP) -d $@ > $(BUILD)/drive.disasm
	$(SIZE) $@

# The reference project's own checks and manifest writer, run from where they are.
$(BUILD)/drive.manifest.json: $(BUILD)/drive.elf
	python3 $(TOOLS)/check_clock_elf.py $< --output $(BUILD)/drive.clock-check.json
	python3 $(TOOLS)/manifest.py $< --prefix "$(PREFIX)" --build-id $(BUILD_ID) --vid $(USB_VID) --pid $(USB_PID) \
	    --opt=$(OPT_SDK) --lto=1 --heap $(HEAP_SIZE) --full-speed 0 --cpu-mhz $(CPU_MHZ) --board $(BOARD)

app: $(BUILD)/DRIVE.APX
$(BUILD)/DRIVE.APX: $(BUILD)/drive.manifest.json
	python3 $(ROOT)/appotech-sdk/tools/pack_app.py $< --output $@
test:
	cd core && cargo test

clean:
	rm -rf $(BUILD) target

-include $(wildcard $(BUILD)/sdk/*.d) $(wildcard $(BUILD)/tusb/*.d) $(wildcard $(BUILD)/p5/*.d)
