// SPDX-License-Identifier: GPL-3.0-or-later
package app.nectarlink.android.ui.remote

import android.annotation.SuppressLint
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothHidDevice
import android.bluetooth.BluetoothHidDeviceAppSdpSettings
import android.bluetooth.BluetoothProfile
import android.content.Context
import androidx.annotation.RequiresApi
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import app.nectarlink.android.R

/** One foreground HID registration. Reports go only to the host selected in the app. */
@RequiresApi(28)
@SuppressLint("MissingPermission")
internal class BluetoothGamepad(private val context: Context, private val adapter: BluetoothAdapter) {
    enum class State { Starting, Ready, Failed }

    var state by mutableStateOf(State.Starting)
        private set
    var selected by mutableStateOf<BluetoothDevice?>(null)
        private set
    var connected by mutableStateOf(false)
        private set
    var connecting by mutableStateOf(false)
        private set

    private var active = true
    private var hid: BluetoothHidDevice? = null
    private var lastReport = BluetoothGamepadReport.encode(PadSnapshot())

    private val callback = object : BluetoothHidDevice.Callback() {
        override fun onAppStatusChanged(pluggedDevice: BluetoothDevice?, registered: Boolean) {
            if (active) {
                state = if (registered) State.Ready else State.Failed
                if (!registered) {
                    connected = false
                    connecting = false
                }
            }
        }

        override fun onConnectionStateChanged(device: BluetoothDevice, connection: Int) {
            if (!active) return
            if (device == selected) {
                connected = connection == BluetoothProfile.STATE_CONNECTED
                connecting = connection == BluetoothProfile.STATE_CONNECTING
                if (!connected) lastReport = BluetoothGamepadReport.encode(PadSnapshot())
            }
        }

        override fun onGetReport(device: BluetoothDevice, type: Byte, id: Byte, bufferSize: Int) {
            if (active && connected && selected == device && type == BluetoothHidDevice.REPORT_TYPE_INPUT &&
                id == BluetoothGamepadReport.ID
            ) {
                runCatching { hid?.replyReport(device, type, id, lastReport) }
            }
        }
    }

    private val listener = object : BluetoothProfile.ServiceListener {
        override fun onServiceConnected(profile: Int, proxy: BluetoothProfile) {
            if (!active) {
                runCatching { adapter.closeProfileProxy(profile, proxy) }
                return
            }
            val device = proxy as BluetoothHidDevice
            hid = device
            val sdp = BluetoothHidDeviceAppSdpSettings(
                context.getString(R.string.gamepad_bluetooth_name),
                "Game controller",
                "NectarLink",
                BluetoothHidDevice.SUBCLASS2_GAMEPAD,
                BluetoothGamepadReport.DESCRIPTOR,
            )
            if (!runCatching { device.registerApp(sdp, null, null, context.mainExecutor, callback) }
                    .getOrDefault(false)
            ) state = State.Failed
        }

        override fun onServiceDisconnected(profile: Int) {
            hid = null
            connected = false
            connecting = false
            if (active) state = State.Failed
        }
    }

    init {
        if (!runCatching { adapter.getProfileProxy(context, listener, BluetoothProfile.HID_DEVICE) }
                .getOrDefault(false)
        ) state = State.Failed
    }

    fun select(host: BluetoothDevice) {
        val device = hid ?: return
        if (!active || state != State.Ready || host.bondState != BluetoothDevice.BOND_BONDED) return
        if (selected != host) {
            send(PadSnapshot())
            selected?.let { runCatching { device.disconnect(it) } }
        }
        selected = host
        connected = runCatching {
            device.getConnectionState(host) == BluetoothProfile.STATE_CONNECTED
        }.getOrDefault(false)
        connecting = !connected && runCatching { device.connect(host) }.getOrDefault(false)
    }

    fun connectionTimedOut() {
        connecting = false
    }

    fun send(pad: PadSnapshot) {
        val host = selected ?: return
        if (!active || !connected) return
        lastReport = BluetoothGamepadReport.encode(pad)
        runCatching { hid?.sendReport(host, BluetoothGamepadReport.ID.toInt(), lastReport) }
    }

    fun close() {
        send(PadSnapshot())
        active = false
        connected = false
        connecting = false
        val device = hid ?: return
        hid = null
        runCatching { device.unregisterApp() }
        runCatching { adapter.closeProfileProxy(BluetoothProfile.HID_DEVICE, device) }
    }
}
