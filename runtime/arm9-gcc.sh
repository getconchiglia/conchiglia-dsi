#!/bin/sh
# Links a program for the ARM9. Cargo calls it instead of the compiler driver. The end of
# its name matters: Rust works out from it which options to pass.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
wraps=
for name in abort fchmod \
    pthread_create pthread_detach pthread_key_create pthread_key_delete pthread_getspecific pthread_setspecific \
    pthread_mutex_init pthread_mutex_destroy pthread_mutex_lock pthread_mutex_trylock \
    pthread_mutex_unlock pthread_cond_init pthread_cond_destroy pthread_cond_signal \
    pthread_cond_broadcast pthread_cond_wait pthread_cond_timedwait \
    socket accept closesocket send recv ioctl connect bind listen shutdown getpeername \
    getsockname getsockopt setsockopt recvfrom sendto; do
    wraps="$wraps -Wl,--wrap=$name"
done
# This processor has no floating point. The functions of the compiler of the console are written
# for it, and take a third of the time of those of Rust, which they replace if they come first.
floats=
for name in dmul ddiv dadd dcmple dcmpeq dcmpun d2iz d2uiz d2f fmul fdiv fadd fcmple fcmpeq \
    fcmpun f2iz f2uiz; do
    floats="$floats -Wl,--undefined=__aeabi_$name"
done
libraries="-ldswifi9 -lfilesystem -lfat -lnds9 -lcalico_ds9"
# The libraries come first too: some of their functions replace those of the C library.
# shellcheck disable=SC2086
exec arm-none-eabi-gcc -specs="$DEVKITPRO/calico/share/ds9.specs" \
    -march=armv5te -mthumb-interwork -Wl,--undefined=__errno $wraps $floats \
    -L"$DEVKITPRO/libnds/lib" -L"$DEVKITPRO/calico/lib" \
    -Wl,--start-group "$root/build/runtime9.o" $libraries -Wl,--end-group -lgcc "$@" \
    -Wl,--start-group $libraries -lsysbase -lc -lpthread -lgcc -Wl,--end-group
