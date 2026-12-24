# The launcher: a program that lists the memory card's APPS folder and starts the programs in it. Build only.
#   make           build/launcher.elf (and build/launcher-linked.elf, with the symbols)
#   make kernel    kernel/ alone, with its checks
# The kernel is a program of its own that is linked first, by itself, then put in the launcher as it is.
ROOT  := $(abspath ../..)
BUILD := $(abspath build)

RUST_TC   ?= $(ROOT)/rust-sdk/toolchain
DYLIB     := $(if $(filter Darwin,$(shell uname -s)),dylib,so)
# The binutils are where the compiler's own `ld` is linked to.
BIN       ?= $(dir $(shell readlink $(RUST_TC)/gcc-install/or1k-appotech-elf/bin/ld || echo $(RUST_TC)/bin/ld))
CROSS     := $(BIN)or1k-appotech-elf-
RUST_GCC  := $(RUST_TC)/rustc_codegen_gcc
TOOLCHAIN ?= $(shell sed -n 's/^channel *= *"\(.*\)"/\1/p' $(RUST_GCC)/rust-toolchain.toml)
TARGET    := $(abspath ../or1k-appotech-none.json)
PYTHON    ?= python3

SHARED      := $(wildcard ../jt5295/src/*.rs ../jt5295/src/*/*.rs) ../jt5295/Cargo.toml $(TARGET)
KERNEL_SRCS := $(wildcard kernel/src/*.rs) kernel/Cargo.toml kernel/kernel.ld $(SHARED)
MENU_SRCS   := kernel/src/api.rs kernel/src/record.rs $(wildcard src/*.rs ../apx/src/*.rs ../apx/src/*/*.rs) Cargo.toml ../apx/Cargo.toml $(SHARED)
BUILD_ID    := $(shell cat $(KERNEL_SRCS) $(MENU_SRCS) launcher.ld Makefile | shasum -a 256 | cut -c1-16)

RUSTFLAGS := -Zcodegen-backend=$(RUST_GCC)/target/release/librustc_codegen_gcc.$(DYLIB) -Cpanic=abort \
    -Cllvm-args=-mappotech -Cllvm-args=-fno-delayed-branch -Cllvm-args=-fno-pic
CARGO := CG_GCCJIT_LIBRARY_PATH=$(RUST_TC)/gcc-install/lib/libgccjit.$(DYLIB) PATH=$(RUST_TC)/gcc-install/bin:$(BIN):$$PATH APX_BUILD_ID=$(BUILD_ID) \
    cargo +$(TOOLCHAIN) build --release --target $(TARGET) -Zjson-target-spec -Zbuild-std-features=compiler-builtins-mem
RELEASE := or1k-appotech-none/release

.PHONY: all kernel clean
all: $(BUILD)/launcher.elf
kernel: $(BUILD)/kernel.o

$(BUILD):
	mkdir -p $@

# With the instructions that hold a small number, which the stock firmware uses throughout: a tenth less code.
KERNEL_CALLS := kernel_mount kernel_open_folder kernel_next kernel_find kernel_read kernel_check kernel_check_more kernel_returned kernel_card_off
$(BUILD)/kernel-linked.elf: $(KERNEL_SRCS) tools/check_kernel.py | $(BUILD)
	RUSTFLAGS='$(RUSTFLAGS) -Cllvm-args=-msfimm -Cllvm-args=-mshftimm' $(CARGO) -Zbuild-std=core,compiler_builtins \
	    --manifest-path kernel/Cargo.toml --target-dir target/kernel
	$(CROSS)ld -EL -Tkernel/kernel.ld --no-warn-rwx-segments --gc-sections -e kernel_start $(addprefix -u ,$(KERNEL_CALLS)) \
	    -Map $(BUILD)/kernel.map -o $@ target/kernel/$(RELEASE)/liblauncher_kernel.a
	$(CROSS)objdump -d --no-show-raw-insn $@ > $(BUILD)/kernel.disasm
	$(CROSS)size $@
	$(PYTHON) tools/check_kernel.py $@ $(BUILD)/kernel.disasm || { rm $@; false; }

# Its contents, and the addresses of its functions for the menu.
$(BUILD)/kernel.o: $(BUILD)/kernel-linked.elf
	$(CROSS)objcopy -O binary $< $(BUILD)/kernel.bin
	cd $(BUILD) && $(CROSS)objcopy -I binary -O elf32-or1k-little --rename-section .data=.kernel,alloc,load,readonly,code kernel.bin $@
$(BUILD)/kernel-names.ld: $(BUILD)/kernel-linked.elf
	$(CROSS)nm $< | awk '$$3 ~ /^(kernel_[a-z_]*|__kernel_start|__kernel_end)$$/ { print $$3 " = 0x" $$1 ";" }' > $@

$(BUILD)/launcher-linked.elf: $(MENU_SRCS) $(BUILD)/kernel.o $(BUILD)/kernel-names.ld launcher.ld
	RUSTFLAGS='$(RUSTFLAGS)' $(CARGO) -Zbuild-std=core,alloc,compiler_builtins
	$(CROSS)ld -EL -Tlauncher.ld --no-warn-rwx-segments --gc-sections --build-id=none -Map $(BUILD)/launcher.map -o $@ \
	    $(BUILD)/kernel-names.ld $(BUILD)/kernel.o target/$(RELEASE)/libvpc_launcher.a
	$(CROSS)size $@

# The program: what is kept in Git, put on a memory card and started. The format is described in program_file.py.
$(BUILD)/launcher.elf: $(BUILD)/launcher-linked.elf $(ROOT)/tools/program_file.py
	$(PYTHON) $(ROOT)/tools/program_file.py pack $< $@ --build-id $(BUILD_ID)

clean:
	rm -rf $(BUILD) target
