package net.or1k.lastdose.ui

import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import net.or1k.lastdose.R

@Composable
fun SyncScreen(state: UiState, onConnect: (String) -> Unit, onDisconnect: () -> Unit, onBack: () -> Unit) = Page {
    val colors = MaterialTheme.colorScheme
    val text = MaterialTheme.typography
    TitleBar(stringResource(R.string.sync), onBack)
    if (state.server != null) {
        PixelCard {
            val error = state.sync.error
            val (color, status) = when {
                error != null -> Palette.warn to errorText(error)
                state.sync.done -> Palette.good to stringResource(R.string.sync_ok)
                else -> Palette.warn to stringResource(R.string.sync_wait)
            }
            Text(status, color = color, style = text.titleMedium)
            Text(
                stringResource(R.string.sync_on_text, state.server),
                Modifier.padding(top = 6.dp),
                style = text.bodyLarge,
            )
            if (error != null) Text(stringResource(R.string.sync_pending), style = text.bodyLarge)
            Spacer(Modifier.height(14.dp))
            PixelButton(stringResource(R.string.disconnect), onDisconnect, Modifier.fillMaxWidth(), ButtonKind.Plain)
        }
        return@Page
    }
    // Not saveable: the code has a secret in it.
    var code by remember { mutableStateOf("") }
    val label = stringResource(R.string.sync_code)
    PixelCard {
        Text(stringResource(R.string.sync_off_text), style = text.bodyLarge)
        Spacer(Modifier.height(14.dp))
        Label(label)
        BasicTextField(
            code,
            { code = it },
            Modifier
                .padding(vertical = 8.dp)
                .fillMaxWidth()
                .pixelFrame(colors.surface, colors.outline)
                .padding(16.dp)
                .semantics { contentDescription = label },
            textStyle = text.bodyLarge.copy(color = colors.onSurface),
            keyboardOptions = KeyboardOptions(
                autoCorrectEnabled = false, keyboardType = KeyboardType.Uri, imeAction = ImeAction.Done,
            ),
            keyboardActions = KeyboardActions(onDone = { onConnect(code) }),
            cursorBrush = SolidColor(colors.primary),
            decorationBox = { field ->
                if (code.isEmpty()) {
                    Text(stringResource(R.string.sync_code_hint), color = colors.outline, style = text.bodyLarge)
                }
                field()
            },
        )
        val error = when (state.connect) {
            ConnectState.Idle, ConnectState.Checking -> null
            ConnectState.BadCode -> R.string.error_code
            ConnectState.Unreachable -> R.string.error_unreachable
            ConnectState.Rejected -> R.string.error_rejected
            ConnectState.Unexpected -> R.string.error_unexpected
        }
        if (error != null) {
            Text(
                stringResource(error),
                Modifier.padding(bottom = 10.dp).semantics { liveRegion = LiveRegionMode.Polite },
                color = colors.error,
                style = text.bodyMedium,
            )
        }
        val checking = state.connect == ConnectState.Checking
        PixelButton(
            stringResource(if (checking) R.string.connecting else R.string.connect),
            { onConnect(code) },
            Modifier.fillMaxWidth(),
            enabled = code.isNotBlank() && !checking,
        )
    }
}
