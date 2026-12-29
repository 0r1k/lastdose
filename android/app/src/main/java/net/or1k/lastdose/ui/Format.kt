package net.or1k.lastdose.ui

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import java.time.Duration
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import net.or1k.lastdose.R
import net.or1k.lastdose.data.Badge

private val DATE_TIME = DateTimeFormatter.ofPattern("MMM dd, yyyy HH:mm", Locale.ENGLISH)
private val DATE_TIME_SECONDS = DateTimeFormatter.ofPattern("MMM dd, yyyy HH:mm:ss", Locale.ENGLISH)

fun dateTime(t: Instant): String = DATE_TIME.format(t.atZone(ZoneId.systemDefault()))

fun dateTimeSeconds(t: Instant): String = DATE_TIME_SECONDS.format(t.atZone(ZoneId.systemDefault()))

/** "04:12:55", or with another separator. */
fun hms(d: Duration, separator: String = ":"): String =
    listOf(d.toHours() % 24, d.toMinutes() % 60, d.seconds % 60).joinToString(separator) { "%02d".format(Locale.ROOT, it) }

/** "3d 04:12:55", without the days when zero. */
fun compact(d: Duration): String = if (d.toDays() == 0L) hms(d) else "${d.toDays()}d ${hms(d)}"

/** "48 hours", "512 days (~1.4 yrs)". */
@Composable
fun milestone(badge: Badge): String {
    val hours = badge.threshold.toHours()
    val days = hours / 24
    return when {
        hours < 72 -> stringResource(R.string.n_hours, hours)
        days < 365 -> stringResource(R.string.n_days, days)
        else -> stringResource(R.string.n_days_years, days, "%.1f".format(Locale.ROOT, days / 365.25))
    }
}
