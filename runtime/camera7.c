// SPDX-License-Identifier: Zlib
//
// Copyright (C) 2011 Dave Murphy (WinterMute)
// Copyright (C) 2023 Epicpkmn11
// Copyright (C) 2023 Adrian "asie" Siekierka
//
// The cameras of the DSi, which are set up through a bus that only this processor can reach.
//
// Adapted from libnds of BlocksDS (camera.twl.c, camerai2c.twl.c and i2c.twl.c) to the system
// library calico: this is not the original. Every wait has a limit here, and a thread of low
// priority does the work, so that nothing else has to wait for a camera that does not answer.
#include <calico.h>

#include "camera.h"

enum { INNER = 0x7A, OUTER = 0x78 };

// ---- The bus -------------------------------------------------------------------------

enum { STOP = 1, START = 2, FAIL = 4, ACK = 0x10, READ = 0x20, RUN = 0xC0, BUSY = 0x80 };

// The first thing that has failed: a register, and the camera above it. Then nothing else is
// tried until the next request.
static u32 failure;

static bool bus_wait(void) {
    for (int i = 0; i < 100000; i++) {
        if (!(REG_I2C_CNT & BUSY)) return true;
    }
    return false;
}

static bool bus_send(u8 data, u8 flags) {
    if (!bus_wait()) return false;
    REG_I2C_DATA = data;
    REG_I2C_CNT = RUN | flags;
    return bus_wait() && REG_I2C_CNT & ACK;
}

static u8 bus_receive(u8 flags) {
    REG_I2C_CNT = RUN | READ | flags;
    bus_wait();
    return REG_I2C_DATA;
}

static void fail(u8 camera, u16 reg) {
    if (!failure) failure = camera << 16 | reg;
}

static void set(u8 camera, u16 reg, u16 value) {
    if (failure) return;
    bool is_done = false;
    i2cLock();
    for (int i = 0; i < 8 && !is_done; i++) {
        is_done = bus_send(camera, START) && bus_send(reg >> 8, 0) && bus_send(reg & 0xFF, 0) &&
                  bus_send(value >> 8, 0) && bus_send(value & 0xFF, STOP);
        if (!is_done) {
            bus_wait();
            REG_I2C_CNT = RUN | FAIL | STOP;
        }
    }
    i2cUnlock();
    if (!is_done) fail(camera, reg);
}

static u16 get(u8 camera, u16 reg) {
    if (failure) return 0;
    bool is_done = false;
    u16 value = 0;
    i2cLock();
    for (int i = 0; i < 8 && !is_done; i++) {
        is_done = bus_send(camera, START) && bus_send(reg >> 8, 0) &&
                  bus_send(reg & 0xFF, STOP) && bus_send(camera | 1, START);
        if (is_done) {
            value = bus_receive(ACK) << 8;
            value |= bus_receive(STOP);
        } else {
            bus_wait();
            REG_I2C_CNT = RUN | FAIL | STOP;
        }
    }
    i2cUnlock();
    if (!is_done) fail(camera, reg);
    return value;
}

static void change(u8 camera, u16 reg, u16 clear, u16 add) {
    u16 value = get(camera, reg);
    set(camera, reg, (value & ~clear) | add);
}

// ---- The processor inside each camera --------------------------------------------------

// It has variables of its own. Those of 8 bits have this in their address.
#define BYTE 0x8000

static void mcu_set(u8 camera, u16 variable, u16 value) {
    set(camera, 0x098C, variable);
    set(camera, 0x0990, value);
}

static u16 mcu_get(u8 camera, u16 variable) {
    set(camera, 0x098C, variable);
    return get(camera, 0x0990);
}

// Waits for these bits of a register or of a variable, for a second at most.
static void await(u16 (*read)(u8, u16), u8 camera, u16 reg, u16 mask, u16 value) {
    for (int i = 0; !failure; i++) {
        if ((read(camera, reg) & mask) == value) return;
        if (i == 1000) return fail(camera, reg);
        threadSleep(1000);
    }
}

enum { COMMAND = BYTE | 0x2103, REFRESH = 5, REFRESH_MODE = 6 };

static void command(u8 camera, u8 what) {
    mcu_set(camera, COMMAND, what);
    await(mcu_get, camera, COMMAND, 0xFF, 0);
}

// ---- What the cameras do ---------------------------------------------------------------

enum {
    PLL_DIVIDERS = 0x0010,
    PLL_OUTPUTS = 0x0012,
    PLL = 0x0014,
    CLOCKS = 0x0016,
    STANDBY = 0x0018,
    RESET = 0x001A,
    SLEW = 0x001E,
    STATUS = 0x301A,
    PIPELINE = 0x3210,
    APERTURE = 0x326C,

    IS_ASLEEP = 1 << 14,
    IS_READY = 1 << 2,
    IS_LOCKED = 1 << 15,
    BYPASS = 1 << 0,
    OUTPUT = 1 << 9,
};

static void await_wakeup(u8 camera) {
    await(get, camera, STANDBY, IS_ASLEEP, 0);
    await(get, camera, STATUS, IS_READY, IS_READY);
}

static void turn_off(u8 camera) {
    change(camera, RESET, OUTPUT, 0);
    change(camera, STANDBY, 0, 1);
    await(get, camera, STANDBY, IS_ASLEEP, IS_ASLEEP);
    await(get, camera, STATUS, IS_READY, 0);
}

static void turn_on(u8 camera) {
    change(camera, STANDBY, 1, 0);
    await_wakeup(camera);
    change(camera, RESET, 0, OUTPUT);
}

// The values are those that the console itself uses.
static void set_up(u8 camera) {
    bool is_outer = camera == OUTER;
    set(camera, RESET, 3);
    set(camera, RESET, 0);
    set(camera, STANDBY, IS_ASLEEP | 0x28);
    set(camera, SLEW, 0x0201);
    set(camera, CLOCKS, 0x42DF);
    await_wakeup(camera);

    mcu_set(camera, 0x02F0, 0x0000);
    mcu_set(camera, 0x02F2, 0x0210);
    mcu_set(camera, 0x02F4, 0x001A);
    mcu_set(camera, 0x2145, 0x02F4);
    mcu_set(camera, BYTE | 0x2134, 1);
    // While it takes large pictures, it goes on as for a film.
    mcu_set(camera, BYTE | 0x2115, mcu_get(camera, BYTE | 0x2115) | 2);
    // Both sizes with the brightness before the colors.
    mcu_set(camera, 0x2755, 2);
    mcu_set(camera, 0x2757, 2);

    set(camera, PLL, 0x2145);
    set(camera, PLL_DIVIDERS, 0x0111);
    set(camera, PLL_OUTPUTS, 0);
    set(camera, PLL, 0x244B);
    set(camera, PLL, 0x304B);
    await(get, camera, PLL, IS_LOCKED, IS_LOCKED);
    change(camera, PLL, BYPASS, 0);

    mcu_set(camera, 0x2703, 256); // The small pictures.
    mcu_set(camera, 0x2705, 192);
    mcu_set(camera, 0x2707, 640); // The large ones.
    mcu_set(camera, 0x2709, 480);
    mcu_set(camera, 0x2715, 1);
    mcu_set(camera, 0x2719, 26);
    mcu_set(camera, 0x271B, 107);
    mcu_set(camera, 0x271D, 107);
    mcu_set(camera, 0x271F, 704);
    mcu_set(camera, 0x2721, 843);
    mcu_set(camera, BYTE | 0x220B, 0);
    mcu_set(camera, BYTE | 0x220C, 6);
    mcu_set(camera, 0x272B, 1);
    mcu_set(camera, 0x272F, 26);
    mcu_set(camera, 0x2731, 107);
    mcu_set(camera, 0x2733, 107);
    mcu_set(camera, 0x2735, 704);
    mcu_set(camera, 0x2737, 843);
    change(camera, PIPELINE, 0, 1 << 3);
    mcu_set(camera, BYTE | 0x2208, 0);
    mcu_set(camera, BYTE | 0x224C, 32);
    mcu_set(camera, BYTE | 0x224F, 112);
    u16 direction = 0x24 | (is_outer ? 1 : 0);
    mcu_set(camera, 0x2717, direction);
    mcu_set(camera, 0x272D, direction);
    // Where it measures the light.
    // The middle, unlike the original: a white code on a dark page would otherwise be so bright
    // that its dark squares disappear.
    mcu_set(camera, BYTE | 0x2202, is_outer ? 0x44 : 0x22);
    mcu_set(camera, BYTE | 0x2203, is_outer ? 0x77 : 0xBB);
    change(camera, CLOCKS, 0, 1 << 5);
    // Among others, the light goes on being measured in large pictures (bit 4).
    mcu_set(camera, BYTE | 0x2115, 0x72);
    mcu_set(camera, BYTE | 0x211F, 1);
    set(camera, APERTURE, is_outer ? 2 << 11 : 1 << 8 | 1 << 11);
    mcu_set(camera, BYTE | 0x2B22, is_outer ? 2 : 1);
    command(camera, REFRESH_MODE);
    command(camera, REFRESH);
}

static u32 serve(u32 request) {
    enum { CHIP = 0x0000, MT9V113 = 0x2280, LIGHT = 0x31 };
    static bool is_on;
    failure = 0;
    switch (request & 0xFF) {
        case CAMERA_SET_UP: {
            // Both, or the pictures of one are upside down. The inner one is not used, so it
            // may be broken.
            set_up(INNER);
            failure = 0;
            set_up(OUTER);
            u32 outer_failure = failure;
            failure = 0;
            turn_off(INNER);
            failure = outer_failure;
            turn_off(OUTER);
            if (!failure && get(OUTER, CHIP) != MT9V113) fail(OUTER, CHIP);
            break;
        }
        case CAMERA_TURN_ON:
            is_on = true;
            turn_on(OUTER);
            i2cWriteRegister8(I2cDev_MCU, LIGHT, 1);
            break;
        case CAMERA_SIZE:
            command(OUTER, request >> 8);
            break;
        case CAMERA_TURN_OFF:
            if (is_on) {
                turn_off(OUTER);
                i2cWriteRegister8(I2cDev_MCU, LIGHT, 0);
            }
            is_on = false;
            break;
    }
    return failure;
}

static int camera_main(void* mailbox) {
    for (;;) {
        u32 request = mailboxRecv(mailbox);
        pxiReply(PxiChannel_Camera, serve(request));
    }
    return 0;
}

void camera_start_server(u8 priority) {
    static Thread thread;
    static Mailbox mailbox;
    static u32 requests[2];
    alignas(8) static u8 stack[0x600];
    if (!systemIsTwlMode()) return;
    mailboxPrepare(&mailbox, requests, 2);
    pxiSetMailbox(PxiChannel_Camera, &mailbox);
    threadPrepare(&thread, camera_main, &mailbox, &stack[sizeof stack], priority);
    threadStart(&thread);
}
