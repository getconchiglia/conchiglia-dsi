// SPDX-License-Identifier: Zlib
//
// Copyright (C) 2023 Adrian "asie" Siekierka
//
// The pictures of the outer camera of the DSi, which only this processor receives.
//
// Adapted from libnds of BlocksDS (camera.twl.c) to the system library calico: this is not the
// original.
#include <malloc.h>
#include <stdlib.h>

#include <nds.h>

#include "camera.h"

// `MK_REG` adds the start of the registers, 0x04000000.
#define REG_CAM_MODULE MK_REG(u16, 0x4200)
#define REG_CAM_CNT MK_REG(u16, 0x4202)
#define REG_CAM_DATA MK_REG(u32, 0x4204)

// Any other address stops the program on a console, and no emulator has a camera to tell.
_Static_assert((uptr)&REG_CAM_MODULE == 0x04004200, "address of the camera");
_Static_assert((uptr)&REG_CAM_CNT == 0x04004202, "address of the camera");
_Static_assert((uptr)&REG_CAM_DATA == 0x04004204, "address of the camera");

enum {
    MODULE_ON = 0x22, // Without reset, and with power.
    LINES_4 = 3,      // That arrive at a time. Otherwise one.
    FLUSH = 1 << 5,
    INTERRUPT = 1 << 11, // As in the original, although nothing waits for it.
    AS_ON_SCREEN = 1 << 13, // 15 bits for the colors, as the screens want them.
    RECEIVE = 1 << 15,

    CHANNEL = 1,
    PHOTO = 640 * 480 * 2,
};

static u16* photo;
static u8 size;
static bool is_coming;

static u32 ask(u32 request) { return pxiSendAndReceive(PxiChannel_Camera, request); }

bool runtime_has_camera(void) { return systemIsTwlMode(); }

static void turn_off(void) {
    REG_NDMAxCNT(CHANNEL) = 0;
    REG_CAM_CNT = (REG_CAM_CNT & ~0x8F00) | FLUSH;
    REG_SCFG_CLK &= ~SCFG_CLK_CAM_EXT;
    threadSleep(100);
    REG_CAM_MODULE = 0;
    REG_SCFG_CLK &= ~SCFG_CLK_CAM_IFACE;
    threadSleep(100);
}

void runtime_camera_close(void) {
    REG_NDMAxCNT(CHANNEL) = 0;
    REG_CAM_CNT &= ~RECEIVE;
    is_coming = false;
    ask(CAMERA_TURN_OFF);
    turn_off();
    free(photo);
    photo = NULL;
}

// Turns on the outer camera. Returns 0, or what has failed: then there is nothing to close.
// It may take a second, or some if the camera does not answer.
u32 runtime_camera_open(void) {
    const u32 access = SCFG_EXT9_HAS_CAM | SCFG_EXT_HAS_NDMA;
    if (!systemIsTwlMode()) return 1;
    REG_SCFG_EXT |= access;
    if ((REG_SCFG_EXT & access) != access) return 2;
    photo = memalign(32, PHOTO);
    if (!photo) return 3;

    // Another program may have left it on.
    if (REG_CAM_MODULE || REG_SCFG_CLK & (SCFG_CLK_CAM_IFACE | SCFG_CLK_CAM_EXT)) turn_off();
    REG_SCFG_CLK |= SCFG_CLK_CAM_IFACE;
    REG_CAM_MODULE = 0;
    threadSleep(100);
    REG_SCFG_CLK |= SCFG_CLK_CAM_EXT;
    threadSleep(100);
    REG_CAM_MODULE = MODULE_ON;
    threadSleep(1000);
    REG_SCFG_CLK &= ~SCFG_CLK_CAM_EXT;
    REG_CAM_CNT &= ~RECEIVE;
    REG_CAM_CNT |= FLUSH;
    REG_CAM_CNT = (REG_CAM_CNT & ~0x0300) | 0x0200;
    REG_CAM_CNT |= 0x0400 | INTERRUPT;
    REG_SCFG_CLK |= SCFG_CLK_CAM_EXT;
    threadSleep(100);
    u32 failure = ask(CAMERA_SET_UP);
    REG_SCFG_CLK &= ~SCFG_CLK_CAM_EXT;
    REG_SCFG_CLK |= SCFG_CLK_CAM_EXT;
    threadSleep(100);
    if (!failure) failure = ask(CAMERA_TURN_ON);
    size = 0;
    is_coming = false;
    if (failure) runtime_camera_close();
    return failure;
}

// Asks for the next picture, of one of `camera_size`. Returns 0, or what has failed.
u32 runtime_camera_start(u8 wanted) {
    REG_NDMAxCNT(CHANNEL) = 0;
    REG_CAM_CNT &= ~RECEIVE;
    is_coming = false;
    if (size != wanted) {
        size = 0;
        u32 failure = ask(CAMERA_SIZE | wanted << 8);
        if (failure) return failure;
        size = wanted;
    }
    bool is_small = size == CAMERA_SMALL;
    // Nothing that is still in the cache may be written over the picture.
    armDCacheFlush(photo, PHOTO);
    REG_CAM_CNT = (REG_CAM_CNT & ~(AS_ON_SCREEN | 15)) | (is_small ? AS_ON_SCREEN | LINES_4 : 0);
    REG_CAM_CNT |= FLUSH;
    REG_CAM_CNT |= RECEIVE;
    REG_NDMAxSAD(CHANNEL) = (u32)&REG_CAM_DATA;
    REG_NDMAxDAD(CHANNEL) = (u32)photo;
    REG_NDMAxTCNT(CHANNEL) = (is_small ? 256 * 192 : 640 * 480) / 2;
    REG_NDMAxWCNT(CHANNEL) = is_small ? 512 : 320;
    REG_NDMAxBCNT(CHANNEL) = 2;
    REG_NDMAxCNT(CHANNEL) = NDMA_DST_MODE(NdmaMode_Increment) | NDMA_SRC_MODE(NdmaMode_Fixed) |
                            NDMA_BLK_WORDS(16) | NDMA_TIMING(NdmaTiming_Camera) |
                            NDMA_TX_MODE(NdmaTxMode_Timing) | NDMA_START;
    is_coming = true;
    return 0;
}

// The picture, once it is complete. It stays as it is until the next call of
// `runtime_camera_start`. Small ones have the colors of the screens, and large ones the
// brightness of each pixel in the first of its two bytes.
const u16* runtime_camera_photo(void) {
    if (!is_coming || ndmaIsBusy(CHANNEL)) return NULL;
    is_coming = false;
    // The camera goes on, so that by now the register says that something was lost in any case.
    REG_CAM_CNT &= ~RECEIVE;
    armDCacheInvalidate(photo, PHOTO);
    return photo;
}
