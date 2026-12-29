package net.or1k.lastdose.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlin.math.ceil
import kotlin.math.floor
import net.or1k.lastdose.R

enum class Mood { Idle, Asleep, Party }

/** Rows of sky above the owl. */
private const val SKY = 3

private val MOON = listOf("..mm..", ".mmms.", "mmsmmm", "mmmmms", ".msmm.", "..mm..")

/** Ray on a branch under the night sky. */
@Composable
fun OwlScene(mood: Mood, frame: () -> Int, modifier: Modifier = Modifier) {
    val description = stringResource(
        when (mood) {
            Mood.Idle -> R.string.owl_awake
            Mood.Asleep -> R.string.owl_asleep
            Mood.Party -> R.string.owl_party
        },
    )
    Canvas(
        modifier
            .fillMaxWidth()
            .pixelFrame(MaterialTheme.colorScheme.outlineVariant, MaterialTheme.colorScheme.outlineVariant)
            .padding(6.dp)
            .height(174.dp)
            .clipToBounds()
            .semantics { contentDescription = description },
    ) {
        val owl = when (mood) {
            Mood.Idle -> owl(frame())
            Mood.Asleep -> sleepingOwl()
            Mood.Party -> partyOwl(frame())
        }
        val cell = floor(size.height / (owl.size + SKY))
        val top = size.height - owl.size * cell
        val left = floor((size.width - owl[0].length * cell) / 2)
        sky(cell, frame())
        if (mood == Mood.Party) confetti(cell, frame())
        // The branch runs through the whole scene.
        for ((row, letter) in listOf(OWL_ROWS to 'T', OWL_ROWS + 1 to 't')) {
            owlColor(letter)?.let { drawRect(it, Offset(0f, top + row * cell), Size(size.width, cell)) }
        }
        sprite(owl, cell, Offset(left, top), ::owlColor)
        if (mood == Mood.Asleep) snore(cell, Offset(left + owl[0].length * cell, top), frame())
    }
}

private fun DrawScope.sky(cell: Float, frame: Int) {
    val band = ceil(size.height / Palette.sky.size)
    Palette.sky.forEachIndexed { i, color -> drawRect(color, Offset(0f, i * band), Size(size.width, band)) }
    val columns = (size.width / cell).toInt()
    for (i in 0 until columns / 3) {
        // A fixed scatter; each star fades out for a moment at its own time.
        val scatter = (i + 1) * 2654435761L ushr 8 and 0xFFFF
        val x = (scatter % columns).toInt()
        val y = (scatter / columns % 17).toInt()
        if ((frame / 4 + i * 7) % 19 != 0) {
            val alpha = if (i % 3 == 0) 0.8f else 0.35f
            drawRect(Palette.star, Offset(x * cell, y * cell), Size(cell, cell), alpha)
        }
    }
    sprite(MOON, cell, Offset(3 * cell, 2 * cell)) {
        when (it) {
            'm' -> Palette.moon
            's' -> Palette.moonShade
            else -> null
        }
    }
}

private fun DrawScope.confetti(cell: Float, frame: Int) {
    val columns = (size.width / cell).toInt()
    val rows = (size.height / cell).toInt()
    for (i in 0 until columns) {
        val y = (frame * (1 + i % 2) + i * 11) % rows
        val color = Palette.rainbow[i % Palette.rainbow.size]
        drawRect(color, Offset(i * 13 % columns * cell, y * cell), Size(cell, cell))
    }
}

private val Z = listOf("####", "..#.", ".#..", "####")

private fun DrawScope.snore(cell: Float, at: Offset, frame: Int) {
    for (i in 0..frame / 6 % 4) {
        if (i == 3) break
        sprite(Z, cell, at + Offset(i * 5 * cell, (8 - i * 5) * cell)) { if (it == '#') Palette.star else null }
    }
}
