// SPDX-License-Identifier: GPL-3.0-or-later
package app.nectarlink.android.ui.remote

import java.nio.ByteBuffer
import java.nio.ByteOrder

/** A standard HID gamepad: buttons, directional hat, two sticks, and two triggers. */
internal object BluetoothGamepadReport {
    const val ID: Byte = 1

    val DESCRIPTOR = intArrayOf(
        0x05, 0x01, 0x09, 0x05, 0xA1, 0x01, 0x85, 1, // Generic Desktop / Game Pad
        0x05, 0x09, 0x19, 1, 0x29, 11, 0x15, 0, 0x25, 1,
        0x75, 1, 0x95, 11, 0x81, 0x02, 0x75, 5, 0x95, 1, 0x81, 0x03,
        0x05, 0x01, 0x09, 0x39, 0x15, 0, 0x25, 7, 0x35, 0, 0x46, 0x3B, 0x01,
        0x65, 0x14, 0x75, 4, 0x95, 1, 0x81, 0x42, 0x75, 4, 0x95, 1, 0x81, 0x03,
        0x65, 0, 0x35, 0, 0x45, 0, // Reset the hat's units and physical range.
        0x09, 0x30, 0x09, 0x31, 0x09, 0x33, 0x09, 0x34,
        0x16, 1, 0x80, 0x26, 0xFF, 0x7F, 0x75, 16, 0x95, 4, 0x81, 0x02,
        0x09, 0x32, 0x09, 0x35, 0x15, 0, 0x26, 0xFF, 0,
        0x75, 8, 0x95, 2, 0x81, 0x02, 0xC0,
    ).map(Int::toByte).toByteArray()

    private val buttonOrder = intArrayOf(
        PadSnapshot.A, PadSnapshot.B, PadSnapshot.X, PadSnapshot.Y,
        PadSnapshot.LB, PadSnapshot.RB, PadSnapshot.BACK, PadSnapshot.START,
        PadSnapshot.LTHUMB, PadSnapshot.RTHUMB, PadSnapshot.GUIDE,
    )

    fun encode(pad: PadSnapshot): ByteArray {
        var buttons = 0
        for ((index, bit) in buttonOrder.withIndex()) {
            if (pad.buttons and bit != 0) buttons = buttons or (1 shl index)
        }
        val hat = when (pad.buttons and PadSnapshot.DPAD) {
            PadSnapshot.UP -> 0
            PadSnapshot.UP or PadSnapshot.RIGHT -> 1
            PadSnapshot.RIGHT -> 2
            PadSnapshot.DOWN or PadSnapshot.RIGHT -> 3
            PadSnapshot.DOWN -> 4
            PadSnapshot.DOWN or PadSnapshot.LEFT -> 5
            PadSnapshot.LEFT -> 6
            PadSnapshot.UP or PadSnapshot.LEFT -> 7
            else -> 8
        }
        return ByteBuffer.allocate(13).order(ByteOrder.LITTLE_ENDIAN)
            .putShort(buttons.toShort()).put(hat.toByte())
            .putShort(pad.lx.toShort()).putShort((-pad.ly).toShort())
            .putShort(pad.rx.toShort()).putShort((-pad.ry).toShort())
            .put(pad.lt.toByte()).put(pad.rt.toByte()).array()
    }
}
