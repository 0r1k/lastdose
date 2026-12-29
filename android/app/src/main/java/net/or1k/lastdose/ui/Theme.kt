package net.or1k.lastdose.ui

import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.sp
import net.or1k.lastdose.R
import net.or1k.lastdose.data.Badge

/** Colors of the terminal app that have no role in Material. */
object Palette {
    val teal = Color(0xFF2DD4BF)
    val good = Color(0xFF7EE787)
    val warn = Color(0xFFE3B341)
    val sky = listOf(Color(0xFF141729), Color(0xFF191D34), Color(0xFF1F2440))
    val star = Color(0xFFC9D1D9)
    val moon = Color(0xFFF2DEB3)
    val moonShade = Color(0xFFDEBE8C)
    val rainbow = listOf(0xFFFF6B6B, 0xFFFFA94D, 0xFFFFD43B, 0xFF69DB7C, 0xFF4DABF7, 0xFF9775FA, 0xFFF783AC).map { Color(it) }

    private val bronze = Color(0xFFD8894B)
    private val silver = Color(0xFFC9D1D9)
    private val gold = Color(0xFFFFD24A)

    /** Bronze, silver and gold tiers; the final badge shimmers. */
    fun tier(badge: Badge, frame: Int): Color = when {
        badge == Badge.LastDose -> rainbow[frame / 2 % rainbow.size]
        badge.ordinal >= 8 -> gold
        badge.ordinal >= 4 -> silver
        else -> bronze
    }
}

private val Colors = darkColorScheme(
    primary = Color(0xFF8B7CF6),
    onPrimary = Color(0xFF16161E),
    secondary = Color(0xFFF5C242),
    onSecondary = Color(0xFF16161E),
    tertiary = Palette.teal,
    onTertiary = Color(0xFF16161E),
    background = Color(0xFF0F111A),
    onBackground = Color(0xFFE6EDF3),
    surface = Color(0xFF0F111A),
    onSurface = Color(0xFFE6EDF3),
    onSurfaceVariant = Color(0xFF9AA4AF),
    surfaceContainer = Color(0xFF171A26),
    surfaceContainerHigh = Color(0xFF262A38),
    error = Color(0xFFFF7B72),
    onError = Color(0xFF16161E),
    outline = Color(0xFF59616C),
    outlineVariant = Color(0xFF3D444D),
)

/** Bold letters for headings and buttons. */
private val Display = FontFamily(Font(R.font.jersey15))

/** The letters of an old terminal for everything else. */
private val Terminal = FontFamily(Font(R.font.vt323))

private fun style(font: FontFamily, size: Int, line: Int) =
    TextStyle(fontFamily = font, fontSize = size.sp, lineHeight = line.sp)

private val Type = Typography(
    headlineMedium = style(Display, 38, 42),
    titleLarge = style(Display, 29, 33),
    titleMedium = style(Display, 24, 28),
    bodyLarge = style(Terminal, 21, 25),
    bodyMedium = style(Terminal, 19, 22),
    labelLarge = style(Display, 23, 27),
    labelMedium = style(Display, 19, 22),
    labelSmall = style(Terminal, 17, 20),
)

/** Always dark: Ray is a night bird. */
@Composable
fun LastDoseTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = Colors, typography = Type) {
        CompositionLocalProvider(LocalContentColor provides Colors.onBackground, content = content)
    }
}
