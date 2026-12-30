// Gives the ARM9 what only this processor can reach.
#include <calico.h>
#include <nds.h>

void camera_start_server(u8 priority);

int main(void) {
    envReadNvramSettings(); // Language, name and touch screen calibration.
    keypadStartExtServer(); // X, Y and the hinge.
    lcdSetIrqMask(DISPSTAT_IE_ALL, DISPSTAT_IE_VBLANK);
    irqEnable(IRQ_VBLANK);
    rtcInit();
    rtcSyncTime();
    pmInit();
    blkInit();
    touchInit();
    touchStartServer(80, MAIN_THREAD_PRIO);
    soundStartServer(MAIN_THREAD_PRIO - 0x10);
    wlmgrStartServer(MAIN_THREAD_PRIO - 8);
    camera_start_server(MAIN_THREAD_PRIO + 8);
    while (pmMainLoop()) {
        threadWaitForVBlank();
    }
    // Dark until the next program starts. The screens would flash white.
    pmicWriteRegister(PmicReg_Control, pmicReadRegister(PmicReg_Control) &
                                           ~(PMIC_CTRL_LCD_BL_TOP | PMIC_CTRL_LCD_BL_BOTTOM));
    return 0;
}
