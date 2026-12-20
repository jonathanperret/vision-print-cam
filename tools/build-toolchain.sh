#!/bin/zsh
# Builds the or1k-appotech-elf toolchain natively on macOS, into Action_Digital_Kids_Camera_DOOM/toolchain/install.
set -e
ROOT=${0:A:h:h}
cd $ROOT/Action_Digital_Kids_Camera_DOOM
export APPOTECH_COMPILERS=$ROOT/compilers
export PATH=/opt/homebrew/opt/texinfo/bin:$PATH
B=/opt/homebrew/opt
for stage in binutils gcc picolibc libgcc; do
  if [ $stage = gcc ]; then export APPOTECH_EXTRA_CONFIGURE="--with-gmp=$B/gmp --with-mpfr=$B/mpfr --with-mpc=$B/libmpc --with-isl=$B/isl"; else export APPOTECH_EXTRA_CONFIGURE=""; fi
  echo "=== STAGE $stage start $(date +%T)"
  python3 toolchain/build.py $stage --jobs 8 > ../logs/build-$stage.log 2>&1 || { echo "=== STAGE $stage FAILED"; tail -40 ../logs/build-$stage.log; exit 1; }
  echo "=== STAGE $stage done $(date +%T)"
done
toolchain/install/bin/or1k-appotech-elf-gcc --version | head -1
