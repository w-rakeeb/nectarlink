// SPDX-License-Identifier: GPL-3.0-or-later
package app.nectarlink.android.ui.remote

import org.junit.Assert.assertArrayEquals
import org.junit.Test

class BluetoothGamepadReportTest {
    @Test
    fun neutralIsCenteredWithNoButtons() {
        assertArrayEquals(
            byteArrayOf(0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0),
            BluetoothGamepadReport.encode(PadSnapshot()),
        )
    }

    @Test
    fun comboEncodesButtonsDiagonalBothSticksAndTriggers() {
        val pad = PadSnapshot(
            buttons = PadSnapshot.A or PadSnapshot.GUIDE or PadSnapshot.UP or PadSnapshot.RIGHT,
            lt = 255, rt = 64, lx = 32767, ly = 32767, rx = -32767, ry = -32767,
        )
        assertArrayEquals(
            byteArrayOf(1, 4, 1, -1, 127, 1, -128, 1, -128, -1, 127, -1, 64),
            BluetoothGamepadReport.encode(pad),
        )
    }
}
