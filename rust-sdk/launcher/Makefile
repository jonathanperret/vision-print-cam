# The launcher: a Rust RAM image that lists the memory card's APPS folder and starts the programs in it. Build only.
#   make        build/LAUNCHER.APX (also build/launcher.elf and its manifest)
# From ../devices/Makefile, without the C drivers of the flash and the card: the card is the business of kernel/, a program of its own that is
# linked first, by itself, then put in the image as it is.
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
NAME    := launcher

RUST_TC   ?= $(ROOT)/rust-sdk/toolchain
DYLIB     := $(if $(filter Darwin,$(shell uname -s)),dylib,so)
RUST_GCC  ?= $(RUST_TC)/rustc_codegen_gcc
GCCJIT    ?= $(RUST_TC)/gcc-install/lib/libgccjit.$(DYLIB)
TOOLCHAIN ?= $(shell sed -n 's/^channel *= *"\(.*\)"/\1/p' $(RUST_GCC)/rust-toolchain.toml)
BACKEND   ?= $(RUST_GCC)/target/release/librustc_codegen_gcc.$(DYLIB)
TARGET_JSON := $(abspath ../or1k-appotech-none.json)
TARGET_NAME := $(basename $(notdir $(TARGET_JSON)))
PROFILE   ?= release
RUST_LIB  := target/$(TARGET_NAME)/$(PROFILE)/libvpc_launcher.a

OPT_SDK  ?= -Os
HEAP_SIZE ?= 32768
USB_VID  ?= 0x1908
USB_PID  ?= 0x3319
CPU_MHZ  ?= 144

SDK_C   := adc.c boot_marks.c buttons.c clock.c debug.c display_st7789.c exception.c gpio.c power.c runtime.c trace.c uart.c watchdog.c
SDK_S   := clock_pair.S hwmuldiv.S
SDK_OBJS := $(patsubst %.c,$(BUILD)/sdk/%.o,$(SDK_C)) $(patsubst %.S,$(BUILD)/sdk/%.o,$(SDK_S))
TINYUSB := $(SDK)/third_party/tinyusb/src
TUSB_UNIT := $(BUILD)/tusb/dcd_apx.o $(BUILD)/tusb/usb_tusb.o $(BUILD)/tusb/msc_disk.o $(BUILD)/tusb/tusb.o $(BUILD)/tusb/tusb_fifo.o $(BUILD)/tusb/usbd.o
KERNEL_LIB  := target/kernel/$(TARGET_NAME)/$(PROFILE)/liblauncher_kernel.a
KERNEL_SRCS := $(wildcard kernel/src/*.rs) kernel/Cargo.toml kernel/kernel.ld $(TARGET_JSON)
RUST_SRCS := kernel/src/api.rs $(wildcard src/*.rs ../apx/src/*.rs ../apx/src/*.S ../apx-sys/src/*.rs) Cargo.toml ../apx/Cargo.toml ../apx-sys/Cargo.toml $(TARGET_JSON)

BUILD_ID := $(shell { cat $(addprefix $(SDK)/src/,$(SDK_C) $(SDK_S) startup.S) $(SDK)/src/tusb/* $(SDK)/include/appotech/*.h $(SDK)/boards/$(BOARD)/* \
    $(RUST_SRCS) $(KERNEL_SRCS) launcher.ld Makefile; \
    printf '%s\n' '$(OPT_SDK)' '$(HEAP_SIZE)' '$(USB_VID)' '$(USB_PID)' '$(CPU_MHZ)'; } | sha256sum | cut -c1-16)

# The flags of all our programs.
COMMON := -mappotech -fno-delayed-branch -fno-pic -ffunction-sections -fdata-sections -fno-common -Wall -Wextra
SDKDEFS := -DAPX_BUILD_ID='"$(BUILD_ID)"' -DAPX_USB_VID=$(USB_VID) -DAPX_USB_PID=$(USB_PID) -DAPX_USB_FORCE_FULL_SPEED=0 \
    -DAPX_CPU_MHZ=$(CPU_MHZ) -DAPX_SPI_TRACE=0 -DAPX_TRACE_KEEP_WDT=0 -DAPX_LAUNCH_SETTLE_TICKS=0 -DAPX_LAUNCH_TRACE_MODE=0 \
    -DAPX_NO_CACHE_ENABLE=0 -DAPX_USB_ENUM_TIMEOUT_TICKS=0 -DAPX_SPI_TRACE_RING_ONLY=0 -DAPX_LVGL_INSTRUMENT=0 \
    -DAPX_LAUNCH_READS=0 -DAPX_LAUNCH_WDT_STOP=0 '-DAPX_LAUNCH_READ_LIST=0xd800' \
    -DAPX_USB_TINYUSB=1 -DAPX_USB_MSC=0 -DAPX_USB_UVC=0 -DAPX_USB_UAC=0
SDKINC  := -I$(SDK)/include -I$(SDK)/boards/$(BOARD) -I$(SDK)/src/tusb -isystem $(TINYUSB)
SDK_CFLAGS := -g $(OPT_SDK) $(COMMON) -Werror $(SDKINC) $(SDKDEFS)
SDK_LTO_CFLAGS := $(SDK_CFLAGS) -flto -fuse-linker-plugin
LTO_PLACED_OBJS := $(BUILD)/sdk/uart.o $(BUILD)/sdk/adc.o
APP_CFLAGS := -g -Os -std=gnu11 $(COMMON) -Werror $(SDKINC) -I$(BUILD) -DAPX_BUILD_ID='"$(BUILD_ID)"'

# What must not be in the image: whatever writes the flash, reads or writes the card beside the kernel, or drives the other boards' sensors and printer.
FORBIDDEN_SYMBOLS := apx_spi_program|apx_spi_erase_sector|apx_sd_(init|read|write|poll)|f_mount|apx_app_launch|apx_camera_(init|start).*|apx_printer_print.*

.DEFAULT_GOAL := all
.PHONY: all clean FORCE
FORCE:
$(BUILD)/buildid.stamp: FORCE | $(BUILD)
	@echo $(BUILD_ID) > $@.tmp; if cmp -s $@.tmp $@; then rm $@.tmp; else mv $@.tmp $@; fi
$(BUILD)/sdk/debug.o $(BUILD)/sdk/trace.o: $(BUILD)/buildid.stamp
all: $(BUILD)/$(NAME).manifest.json $(BUILD)/LAUNCHER.APX

$(BUILD) $(BUILD)/sdk $(BUILD)/tusb:
	mkdir -p $@

$(BUILD)/sdk/%.o: $(SDK)/src/%.c | $(BUILD)/sdk
	$(CC) $(if $(filter $@,$(LTO_PLACED_OBJS)),$(SDK_CFLAGS),$(SDK_LTO_CFLAGS)) $(EXTRA_FILE_CFLAGS) -MMD -MP -c $< -o $@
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

RUSTFLAGS := -Zcodegen-backend=$(BACKEND) -Cpanic=abort \
    -Cllvm-args=-mappotech -Cllvm-args=-fno-delayed-branch -Cllvm-args=-fno-pic

CARGO := CG_GCCJIT_LIBRARY_PATH=$(GCCJIT) PATH=$(abspath $(dir $(GCCJIT))../bin):$(PREFIX)/bin:$$PATH \
    cargo +$(TOOLCHAIN) build $(if $(filter release,$(PROFILE)),--release) --target $(TARGET_JSON) -Zjson-target-spec

$(RUST_LIB): $(RUST_SRCS) $(BUILD)/buildid.stamp
	APX_BUILD_ID=$(BUILD_ID) RUSTFLAGS='$(RUSTFLAGS)' $(CARGO) -Zbuild-std=core,alloc,compiler_builtins

# The kernel. With the instructions that hold a small number, which the stock firmware uses throughout: a tenth less code.
$(KERNEL_LIB): $(KERNEL_SRCS)
	RUSTFLAGS='$(RUSTFLAGS) -Cllvm-args=-msfimm -Cllvm-args=-mshftimm' $(CARGO) -Zbuild-std=core,compiler_builtins \
	    --manifest-path kernel/Cargo.toml --target-dir target/kernel

# Whatever it needs that is not here stops the link. The SDK's clock change is here, and so in the image twice.
KERNEL_CALLS := kernel_mount kernel_open_folder kernel_next kernel_find kernel_read kernel_check kernel_check_more kernel_card_off
$(BUILD)/kernel.elf: $(KERNEL_LIB) $(BUILD)/sdk/clock_pair.o $(BUILD)/sdk/hwmuldiv.o kernel/kernel.ld tools/check_kernel.py
	$(CROSS)ld -EL -Tkernel/kernel.ld --no-warn-rwx-segments --gc-sections -e kernel_start $(addprefix -u ,$(KERNEL_CALLS)) \
	    -Map $(BUILD)/kernel.map -o $@ $(KERNEL_LIB) $(BUILD)/sdk/clock_pair.o $(BUILD)/sdk/hwmuldiv.o
	python3 $(TOOLS)/check_clock_elf.py $@ --output $(BUILD)/kernel.clock-check.json
	$(OBJDUMP) -d --no-show-raw-insn $@ > $(BUILD)/kernel.disasm
	python3 tools/check_kernel.py $@ $(BUILD)/kernel.disasm
	$(SIZE) $@

# Its contents, and the addresses of its functions for the menu.
$(BUILD)/kernel.o: $(BUILD)/kernel.elf
	$(CROSS)objcopy -O binary $< $(BUILD)/kernel.bin
	printf '.nodelay\n.section .kernel,"ax"\n.incbin "$(BUILD)/kernel.bin"\n' | $(CC) $(COMMON) -x assembler -c - -o $@
$(BUILD)/kernel-names.ld: $(BUILD)/kernel.elf
	$(CROSS)nm $< | awk '$$3 ~ /^(kernel_[a-z_]*|__kernel_start|__kernel_end)$$/ { print $$3 " = 0x" $$1 ";" }' > $@

$(BUILD)/$(NAME).elf: $(BUILD)/sdk/startup.o $(RUST_LIB) $(BUILD)/libappotech.a $(BUILD)/kernel.o $(BUILD)/kernel-names.ld launcher.ld
	$(CC) $(SDK_LTO_CFLAGS) -Wl,-u,stdout,-u,sbrk,-u,__mulsi3,-u,__udivsi3,-u,__divsi3,-u,__umodsi3,-u,__modsi3 -nostartfiles -Tlauncher.ld \
	    -Wl,-e,_start,--gc-sections,--build-id=none,--defsym=APX_HEAP_SIZE=$(HEAP_SIZE),-Map,$(BUILD)/$(NAME).map -o $@ \
	    $(BUILD)/kernel-names.ld $(BUILD)/kernel.o $(BUILD)/sdk/startup.o -Wl,--start-group $(RUST_LIB) $(BUILD)/libappotech.a -Wl,--end-group
	@if $(CROSS)nm $@ | grep -wE '$(FORBIDDEN_SYMBOLS)'; then echo '$@: contains code it must not (see the top of the Makefile)' >&2; rm -f $@; exit 1; fi
	@python3 ../devices/tools/hide_home.py $@
	$(OBJDUMP) -d $@ > $(BUILD)/$(NAME).disasm
	$(SIZE) $@

$(BUILD)/$(NAME).manifest.json: $(BUILD)/$(NAME).elf
	python3 $(TOOLS)/check_clock_elf.py $< --output $(BUILD)/$(NAME).clock-check.json
	python3 $(TOOLS)/manifest.py $< --prefix "$(PREFIX)" --build-id $(BUILD_ID) --vid $(USB_VID) --pid $(USB_PID) \
	    --opt=$(OPT_SDK) --lto=1 --heap $(HEAP_SIZE) --full-speed 0 --cpu-mhz $(CPU_MHZ) --board $(BOARD)

# The same image as one file.
$(BUILD)/LAUNCHER.APX: $(BUILD)/$(NAME).manifest.json
	python3 $(TOOLS)/pack_app.py $< --output $@

clean:
	rm -rf $(BUILD) target

-include $(wildcard $(BUILD)/sdk/*.d) $(wildcard $(BUILD)/tusb/*.d)
