// SPDX-License-Identifier: GPL-3.0-or-later
package app.nectarlink.android.ui.remote

import android.Manifest
import android.annotation.SuppressLint
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothManager
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.RequiresApi
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.nectarlink.android.R
import kotlinx.coroutines.delay

@RequiresApi(28)
@SuppressLint("MissingPermission")
@Composable
internal fun BluetoothGamepadConnection(active: Boolean, onBack: () -> Unit): BluetoothGamepad? {
    val context = LocalContext.current
    val adapter = remember(context) { context.getSystemService(BluetoothManager::class.java)?.adapter }
    val permissions = remember {
        if (Build.VERSION.SDK_INT >= 31) {
            arrayOf(Manifest.permission.BLUETOOTH_CONNECT, Manifest.permission.BLUETOOTH_ADVERTISE)
        } else emptyArray()
    }
    var refresh by remember { mutableIntStateOf(0) }
    val permissionRequest = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        refresh++
    }
    val bluetoothRequest = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        refresh++
    }
    val discoverableRequest = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) {}
    val permitted = remember(refresh, active) {
        permissions.all { context.checkSelfPermission(it) == PackageManager.PERMISSION_GRANTED }
    }
    val enabled = remember(refresh, active) { adapter?.isEnabled == true }
    var session by remember { mutableStateOf<BluetoothGamepad?>(null) }
    DisposableEffect(adapter, active, enabled, permitted, refresh) {
        val opened = if (active && enabled && permitted && adapter != null) {
            BluetoothGamepad(context.applicationContext, adapter)
        } else null
        session = opened
        onDispose {
            opened?.close()
            session = null
        }
    }

    var hosts by remember { mutableStateOf(emptyList<android.bluetooth.BluetoothDevice>()) }
    LaunchedEffect(adapter, permitted, enabled, active, session?.connected) {
        if (adapter == null || !permitted || !enabled || !active || session?.connected == true) {
            return@LaunchedEffect
        }
        while (true) {
            hosts = runCatching { adapter.bondedDevices.sortedBy { it.name.orEmpty() } }.getOrDefault(emptyList())
            delay(1_000)
        }
    }
    val current = session
    LaunchedEffect(current?.selected, current?.connecting) {
        if (current?.connecting == true) {
            delay(10_000)
            current.connectionTimedOut()
        }
    }
    if (!active || current?.connected == true) return current

    val state = current?.state
    val title = when {
        adapter == null -> R.string.gamepad_bluetooth_unavailable
        !permitted -> R.string.gamepad_bluetooth_permission
        !enabled -> R.string.gamepad_bluetooth_turn_on
        state == BluetoothGamepad.State.Failed -> R.string.gamepad_bluetooth_unavailable
        else -> R.string.gamepad_bluetooth_name
    }
    AlertDialog(
        onDismissRequest = onBack,
        title = { Text(stringResource(title)) },
        text = {
            if (state == BluetoothGamepad.State.Ready) {
                Column(Modifier.heightIn(max = 154.dp).verticalScroll(rememberScrollState())) {
                    Text(stringResource(R.string.gamepad_bluetooth_pick_host))
                    for (host in hosts) {
                        val name = runCatching { host.name }.getOrNull() ?: host.address
                        TextButton(onClick = { current.select(host) }) {
                            Text(when {
                                host != current.selected -> name
                                current.connecting -> stringResource(R.string.pair_connecting, name)
                                else -> stringResource(R.string.gamepad_failed, name)
                            })
                        }
                    }
                }
            }
        },
        confirmButton = {
            when {
                !permitted -> TextButton(onClick = { permissionRequest.launch(permissions) }) {
                    Text(stringResource(R.string.gamepad_bluetooth_allow))
                }
                !enabled -> TextButton(onClick = {
                    bluetoothRequest.launch(Intent(BluetoothAdapter.ACTION_REQUEST_ENABLE))
                }) { Text(stringResource(R.string.gamepad_bluetooth_turn_on)) }
                state == BluetoothGamepad.State.Failed -> TextButton(onClick = { refresh++ }) {
                    Text(stringResource(R.string.gamepad_retry))
                }
                state == BluetoothGamepad.State.Ready -> TextButton(onClick = {
                    discoverableRequest.launch(Intent(BluetoothAdapter.ACTION_REQUEST_DISCOVERABLE)
                        .putExtra(BluetoothAdapter.EXTRA_DISCOVERABLE_DURATION, 120))
                }) { Text(stringResource(R.string.gamepad_bluetooth_pair)) }
                else -> Unit
            }
        },
        dismissButton = { TextButton(onClick = onBack) { Text(stringResource(R.string.action_cancel)) } },
    )
    return current
}
