// What the ARM9 asks of the ARM7 about the cameras of the DSi. The answer is 0, or what has
// failed.
#pragma once

enum camera_request {
    CAMERA_SET_UP,
    CAMERA_TURN_ON,  // The outer one, with its light.
    CAMERA_SIZE,     // One of `camera_size`, in the bits from 8 on.
    CAMERA_TURN_OFF,
};

// The numbers are those of the camera.
enum camera_size {
    CAMERA_SMALL = 1, // 256 x 192
    CAMERA_LARGE = 2, // 640 x 480
};
