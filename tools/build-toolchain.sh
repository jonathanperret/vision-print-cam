#!/bin/bash
# Builds, from their sources, the assembler, the linker and the Rust compiler back end for the camera's processor (AppoTech JT5295, OpenRISC).
# The GCC under that back end compiles C too: it gets a C library (picolibc) and libgcc, which only doom/image uses.
# `cargo vpc setup` downloads the same thing ready made: this is for .github/workflows/rust-toolchain.yml, which publishes it for macOS
# (arm64) and Linux (x64, arm64), and for other machines.
#   tools/build-toolchain.sh FOLDER [binutils|gccjit|libc|backend|package]...      all five by default, in this order
# Result: FOLDER/out, to be put in place of rust-sdk/toolchain, and from `package` FOLDER/rust-jt5295-SYSTEM.tar.gz.
# Needs git, make, bison, flex, texinfo, perl, a C++ compiler, rustup, and gmp, mpfr, mpc, isl (macOS: brew install gmp mpfr libmpc isl texinfo;
# Linux: README.md, "On Linux"); `libc` also meson and ninja.
set -euo pipefail
BINUTILS=6ce87bbc521cf46eaee9a1f7ef61cee2cdfb3e32     # 2.47
BACKEND=43c8b8dc57b474a066cad0e720065d67acd6d334      # rustc_codegen_gcc; it names its GCC in libgccjit.version
PICOLIBC=2ae376c6cdf4fef90ca2388ecf7a07457fa63cff     # 1.8.12
FROM=https://github.com/jonathanperret                # forks, where tags vpc-... keep these commits

[ $# -ge 1 ] || { sed -n '2,10s/^# \{0,1\}//p' "$0"; exit 2; }
PATCHES=$(cd "$(dirname "$0")/../rust-sdk/patches" && pwd)
mkdir -p "$1"; WORK=$(cd "$1" && pwd); shift
OUT=$WORK/out LICENSES=$WORK/licenses TARGET=or1k-appotech-elf
JOBS=${JOBS:-$(getconf _NPROCESSORS_ONLN)}
[ $# -gt 0 ] || set -- binutils gccjit libc backend package
case $(uname -m) in aarch64|arm64) ARCH=arm64 ;; x86_64) ARCH=x64 ;; *) ARCH=$(uname -m) ;; esac     # as the archives are named
LIBRARIES=() DYLIB=so SYSTEM=$(uname -s | tr A-Z a-z)-$ARCH
if [ "$(uname -s)" = Darwin ]; then
    B=$(brew --prefix)/opt DYLIB=dylib SYSTEM=macos-$ARCH
    LIBRARIES=(--with-gmp="$B/gmp" --with-mpfr="$B/mpfr" --with-mpc="$B/libmpc" --with-isl="$B/isl")
    export PATH="$B/texinfo/bin:$PATH"
fi
mkdir -p "$OUT/bin" "$LICENSES"

fetch() {       # NAME REPOSITORY COMMIT: the sources alone, in WORK/NAME, unpatched
    rm -rf "${WORK:?}/$1"; mkdir -p "$WORK/$1" "$LICENSES/$1"
    git -C "$WORK/$1" init -q
    git -C "$WORK/$1" fetch -q --depth=1 "$FROM/$2" "$3"
    git -C "$WORK/$1" checkout -q FETCH_HEAD
    find "$WORK/$1" -maxdepth 1 \( -name 'COPYING*' -o -name 'LICENSE*' \) -exec cp {} "$LICENSES/$1/" \;
}
logged() {      # LOG COMMAND...
    local log=$WORK/$1.log; shift
    "$@" > "$log" 2>&1 || { tail -80 "$log"; echo "failed; the whole log: $log"; exit 1; }
}

binutils() {
    fetch binutils-gdb binutils-gdb $BINUTILS
    git -C "$WORK/binutils-gdb" apply "$PATCHES/binutils-jt5295.patch"
    rm -rf "$WORK/binutils-build" "$WORK/binutils"; mkdir "$WORK/binutils-build"; cd "$WORK/binutils-build"
    logged binutils-configure ../binutils-gdb/configure --target=$TARGET --prefix="$WORK/binutils" --disable-nls --disable-werror --disable-multilib \
        --disable-gdb --disable-gdbserver --disable-sim --disable-gprofng --disable-shared --disable-maintainer-mode
    logged binutils-make make -j"$JOBS" all-binutils all-gas all-ld
    logged binutils-install make install-binutils install-gas install-ld
    for tool in addr2line ar as ld nm objcopy objdump ranlib readelf size strip; do
        cp "$WORK/binutils/bin/$TARGET-$tool" "$OUT/bin/"
    done
    cd "$WORK"; rm -rf binutils-build binutils-gdb binutils
}

backend_sources() {
    [ -f "$WORK/rustc_codegen_gcc/libgccjit.version" ] || fetch rustc_codegen_gcc rustc_codegen_gcc $BACKEND
}

gccjit() {
    backend_sources
    fetch rust-lang-gcc gcc "$(cat "$WORK/rustc_codegen_gcc/libgccjit.version")"
    cd "$WORK/rust-lang-gcc"
    git apply "$PATCHES/gcc-jt5295.patch"
    git apply "$PATCHES/gcc-or1k-appotech-no-msync.patch"
    # jit-target.h was only ever built with libstdc++: it calls std::_Hash_bytes, replaced by an FNV-1a hash, and includes <unordered_map> and
    # <unordered_set> after system.h, whose macros (isprint ...) then break libc++'s <locale>. system.h includes them itself, before safe-ctype.h.
    perl -0pi -e 's/return std::_Hash_bytes \(s, std::strlen \(s\), seed\);/(void) seed; size_t h = 14695981039346656037ULL; for (; *s; s++) h = (h ^ (unsigned char) *s) * 1099511628211ULL; return h;/' gcc/jit/jit-target.h
    perl -0pi -e 's/(# include <type_traits>\n)/$1# include <string>\n# include <vector>\n# include <unordered_map>\n# include <unordered_set>\n/' gcc/system.h
    if grep -q _Hash_bytes gcc/jit/jit-target.h; then echo "jit-target.h fix did not apply"; exit 1; fi
    grep -q "include <unordered_set>" gcc/system.h || { echo "system.h fix did not apply"; exit 1; }
    # On Darwin the exported names come from libgccjit.exports, which lacks the fork's new ones; libgccjit.map has them all.
    grep -oE '^[[:space:]]+gcc_jit_[A-Za-z0-9_]+;' gcc/jit/libgccjit.map | tr -d ' \t;' | sort -u | sed 's/^/_/' > "$WORK/jit-names"
    { grep -vxFf gcc/jit/libgccjit.exports "$WORK/jit-names" || true; } > "$WORK/jit-missing"
    cat "$WORK/jit-missing" >> gcc/jit/libgccjit.exports
    rm -rf "$WORK/gcc-build" "$OUT/gcc-install"; mkdir "$WORK/gcc-build"; cd "$WORK/gcc-build"
    logged gcc-configure ../rust-lang-gcc/configure --target=$TARGET --prefix="$OUT/gcc-install" --enable-languages=jit --enable-host-shared \
        --enable-checking=release --disable-bootstrap --disable-multilib --disable-nls --disable-werror --without-headers \
        --disable-shared --disable-threads --disable-libssp --disable-libquadmath --disable-libgomp --disable-libatomic \
        --with-as="$OUT/bin/$TARGET-as" --with-ld="$OUT/bin/$TARGET-ld" ${LIBRARIES[@]+"${LIBRARIES[@]}"}
    logged gcc-make make -j"$JOBS" all-gcc
    logged gcc-install make install-gcc
    # Where libgccjit's driver looks for them, wherever the folder is moved.
    mkdir -p "$OUT/gcc-install/$TARGET/bin"
    for tool in as ld; do ln -sf "../../../bin/$TARGET-$tool" "$OUT/gcc-install/$TARGET/bin/$tool"; done
}

# The C library, then GCC's own library, from the build that `gccjit` left: for programs in C, compiled by the same GCC. In gcc-install, where
# its driver looks for headers and libraries.
libc() {
    [ -f "$WORK/gcc-build/Makefile" ] || { echo "libc: run gccjit first, in the same folder"; exit 1; }
    local flags="-Os -mappotech -fno-delayed-branch -fno-pic -ffunction-sections -fdata-sections" gcc=$OUT/gcc-install
    export PATH="$gcc/bin:$OUT/bin:$PATH"
    fetch picolibc picolibc $PICOLIBC
    git -C "$WORK/picolibc" apply "$PATCHES/picolibc-jt5295.patch"
    cat > "$WORK/picolibc-cross.ini" <<END
[binaries]
c = '$TARGET-gcc'
ar = '$TARGET-ar'
as = '$TARGET-as'
ld = '$TARGET-ld'
strip = '$TARGET-strip'

[host_machine]
system = 'none'
cpu_family = 'or1k'
cpu = 'jt5295'
endian = 'little'

[built-in options]
c_args = ['-mappotech', '-fno-delayed-branch', '-fno-pic', '-ffunction-sections', '-fdata-sections']
c_link_args = ['-mappotech', '-nostdlib']

[properties]
needs_exe_wrapper = true
END
    rm -rf "$WORK/picolibc-build"
    logged picolibc-setup meson setup "$WORK/picolibc-build" "$WORK/picolibc" --cross-file "$WORK/picolibc-cross.ini" --prefix="$gcc/$TARGET" \
        -Dincludedir=include -Dlibdir=lib -Dspecsdir=none -Dmultilib=false -Dpicocrt=false -Dsemihost=false -Dsingle-thread=true \
        -Dthread-local-storage=false -Dformat-default=integer -Dio-long-long=true -Dposix-console=false -Datomic-ungetc=false \
        -Dprintf-small-ultoa=true -Dinitfini-array=false --buildtype=minsize
    logged picolibc-make ninja -C "$WORK/picolibc-build" -j"$JOBS"
    logged picolibc-install ninja -C "$WORK/picolibc-build" install
    cd "$WORK/gcc-build"
    logged libgcc-make make -j"$JOBS" CFLAGS_FOR_TARGET="$flags" all-target-libgcc
    logged libgcc-install make CFLAGS_FOR_TARGET="$flags" install-target-libgcc
    echo 'int main(void) { return 0; }' > "$WORK/try.c"
    "$gcc/bin/$TARGET-gcc" -mappotech -nostartfiles -nostdlib -Wl,-e,main -o "$WORK/try.elf" "$WORK/try.c" -lc -lgcc
    cd "$WORK"; rm -rf gcc-build rust-lang-gcc picolibc picolibc-build try.c try.elf
}

backend() {
    backend_sources
    cd "$WORK/rustc_codegen_gcc"
    git checkout -q . && git apply "$PATCHES/rustc_codegen_gcc.patch"
    echo "gcc-path = \"$OUT/gcc-install/lib\"" > config.toml
    ./y.sh prepare --cross
    ./y.sh build --release
    mkdir -p "$OUT/rustc_codegen_gcc/target/release"
    cp target/release/librustc_codegen_gcc.$DYLIB "$OUT/rustc_codegen_gcc/target/release/"
    cp rust-toolchain.toml libgccjit.version "$OUT/rustc_codegen_gcc/"
}

# The licences travel with the binaries, and a note says where the source is ($SOURCES, or this repository's scripts).
package() {
    rm -rf "$OUT/LICENSES"; cp -R "$LICENSES" "$OUT/LICENSES"
    # On Linux GCC's programs carry their debugging data, nine tenths of their size; on macOS it stays in the build's object files.
    if [ "$(uname -s)" = Linux ]; then
        find "$OUT/bin" "$OUT/gcc-install" "$OUT/rustc_codegen_gcc" -type f \( -perm -u+x -o -name '*.so*' \) -exec strip --strip-debug {} \; 2> /dev/null || true
    fi
    cat > "$OUT/SOURCES.txt" <<END
These binaries are covered by the licences in LICENSES/: binutils, GCC and libgccjit, GNU GPL version 3 or later, libgcc with the GCC Runtime
Library Exception; picolibc, BSD-style; rustc_codegen_gcc, MIT or Apache 2.0. Their complete corresponding source: ${SOURCES:-$FROM/vision-print-cam}
that is the trees at the tags vpc-... of $FROM/binutils-gdb, gcc, picolibc and rustc_codegen_gcc, and our patches (rust-sdk/patches/) and
build script (tools/build-toolchain.sh).
END
    tar -C "$OUT" -czf "$WORK/rust-jt5295-$SYSTEM.tar.gz" LICENSES SOURCES.txt bin gcc-install rustc_codegen_gcc
}

for step in "$@"; do
    case $step in binutils|gccjit|libc|backend|package) ;; *) echo "no step $step"; exit 2 ;; esac
    echo "=== $step"; "$step"
done
