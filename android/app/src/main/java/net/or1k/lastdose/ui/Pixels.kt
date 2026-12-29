package net.or1k.lastdose.ui

import android.animation.ValueAnimator
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import java.time.Instant
import kotlin.math.floor
import kotlin.math.max
import kotlinx.coroutines.delay

/** One art pixel of frames and buttons. */
private val UNIT = 3.dp
private const val FRAME_MS = 125L

/** Counts animation frames while the app is visible; stands still if the user turned animations off. */
@Composable
fun rememberFrame(): State<Int> {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    return produceState(0, lifecycle) {
        if (!ValueAnimator.areAnimatorsEnabled()) return@produceState
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                delay(FRAME_MS)
                value++
            }
        }
    }
}

/** The trusted time, updated while the app is visible. */
@Composable
fun rememberNow(clock: () -> Instant?): State<Instant?> {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    return produceState(clock(), lifecycle) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                value = clock()
                delay(FRAME_MS)
            }
        }
    }
}

/** Draws a sprite with square pixels of [cell] px, so there are never seams between them. */
fun DrawScope.sprite(s: Sprite, cell: Float, at: Offset = Offset.Zero, color: (Char) -> Color?) {
    s.forEachIndexed { y, row ->
        var x = 0
        while (x < row.length) {
            val from = x
            while (x < row.length && row[x] == row[from]) x++
            color(row[from])?.let {
                drawRect(it, at + Offset(from * cell, y * cell), Size((x - from) * cell, cell))
            }
        }
    }
}

/** A sprite as an image; a null [description] marks it as decoration. */
@Composable
fun PixelImage(s: Sprite, width: Dp, description: String?, modifier: Modifier = Modifier, color: (Char) -> Color?) {
    val semantics = if (description == null) Modifier else Modifier.semantics { contentDescription = description }
    Canvas(modifier.size(width, width * s.size / s[0].length).then(semantics)) {
        val cell = max(1f, floor(size.width / s[0].length))
        val left = floor((size.width - cell * s[0].length) / 2)
        sprite(s, cell, Offset(left, 0f), color)
    }
}

/** A filled frame with stepped pixel corners. */
fun Modifier.pixelFrame(fill: Color, border: Color): Modifier = drawBehind {
    val u = UNIT.roundToPx().toFloat()
    val (w, h) = size
    drawRect(border, Offset(2 * u, 0f), Size(w - 4 * u, h))
    drawRect(border, Offset(0f, 2 * u), Size(w, h - 4 * u))
    drawRect(border, Offset(u, u), Size(w - 2 * u, h - 2 * u))
    drawRect(fill, Offset(2 * u, u), Size(w - 4 * u, h - 2 * u))
    drawRect(fill, Offset(u, 2 * u), Size(w - 2 * u, h - 4 * u))
}

@Composable
fun PixelCard(
    modifier: Modifier = Modifier,
    border: Color = MaterialTheme.colorScheme.outlineVariant,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(
        modifier.fillMaxWidth().pixelFrame(MaterialTheme.colorScheme.surfaceContainer, border).padding(16.dp),
        content = content,
    )
}

enum class ButtonKind { Primary, Danger, Plain }

/** A button with a shadow edge that sinks when pressed. */
@Composable
fun PixelButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    kind: ButtonKind = ButtonKind.Primary,
    enabled: Boolean = true,
) {
    val colors = MaterialTheme.colorScheme
    val (fill, ink) = when {
        !enabled -> colors.surfaceContainerHigh to colors.onSurfaceVariant
        kind == ButtonKind.Primary -> colors.secondary to colors.onSecondary
        kind == ButtonKind.Danger -> colors.error to colors.onError
        else -> colors.surfaceContainerHigh to colors.onSurface
    }
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val shade = lerp(fill, Color.Black, 0.45f)
    Box(
        modifier
            .heightIn(min = 52.dp)
            .clickable(interaction, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
            .drawBehind {
                val u = UNIT.roundToPx().toFloat()
                val (w, h) = size
                drawRect(shade, Offset(u, 2 * u), Size(w - 2 * u, h - 2 * u))
                drawRect(shade, Offset(0f, 3 * u), Size(w, h - 4 * u))
                val sink = if (pressed) u else 0f
                val face = h - 2 * u
                drawRect(fill, Offset(u, sink), Size(w - 2 * u, face))
                drawRect(fill, Offset(0f, sink + u), Size(w, face - 2 * u))
            }
            .padding(horizontal = 16.dp, vertical = 10.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text,
            Modifier.offset(y = if (pressed) UNIT / 2 else -UNIT / 2),
            color = ink,
            textAlign = TextAlign.Center,
            style = MaterialTheme.typography.labelLarge,
        )
    }
}

/** A progress bar made of blocks that go from violet to teal. */
@Composable
fun PixelBar(progress: Float, modifier: Modifier = Modifier) {
    val colors = MaterialTheme.colorScheme
    val (from, to, empty) = Triple(colors.primary, colors.tertiary, colors.surfaceContainerHigh)
    Canvas(modifier) {
        val block = 8.dp.roundToPx().toFloat()
        val gap = 2.dp.roundToPx().toFloat()
        val n = floor((size.width + gap) / (block + gap)).toInt()
        val full = floor(progress * n).toInt()
        for (i in 0 until n) {
            val color = if (i < full) lerp(from, to, i / max(1f, n - 1f)) else empty
            drawRect(color, Offset(i * (block + gap), 0f), Size(block, size.height))
        }
    }
}
