# TCP of dswifi

The part of [dswifi](https://github.com/devkitPro/dswifi) 2.1.0 that implements TCP, with the headers it needs. It takes
the place of the same object in `libdswifi9.a`; the rest of the library is that of devkitPro. The license is in
[LICENSE](LICENSE).

## Changes

The library told the other side that it could receive 1400 bytes, whatever the space in its buffer. A server sends that
much, then waits for the answer: a file of 500 KB takes almost 500 round trips, or 36 seconds with a server that is
75 ms away. The changes, marked with `Conchiglia` in the sources, are:

| File | Change |
| --- | --- |
| `sgIP_TCP.c` | All the free space in the buffer is offered. The packet that opens a connection says that packets may have 1400 bytes of data, or servers must assume 536 |
| `sgIP_Config.h` | The buffer for incoming data has 12 KB instead of 8 |

The buffer is no larger because the wireless driver has room for few packets of that size, and what arrives out of order
is discarded: with many packets at once, a loss costs more than the larger buffer gains.

In a simulation that runs this code on a computer, against a server 75 ms away, 250 KB arrive in 2.2 seconds instead of
18.1. With 1% of the packets lost, they take 3.2 seconds instead of 19.4.

## Update

The structures must be the same as in the rest of the library, so `build.sh` stops if the installed version is another.
To update, replace the files with those of the new version, apply the changes again if they are still needed, and change
the checksum in `build.sh`. The size of the buffer is also known to `FIONREAD` in `sgIP_sockets.c`, which the program
does not use.
