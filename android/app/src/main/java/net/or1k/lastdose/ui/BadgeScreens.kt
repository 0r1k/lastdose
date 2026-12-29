package net.or1k.lastdose.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import java.time.Instant
import net.or1k.lastdose.R
import net.or1k.lastdose.data.Badge
import net.or1k.lastdose.data.Counter
import net.or1k.lastdose.data.Habit

/** All badges of a habit; the chosen one is described above the grid. */
@Composable
fun BadgesScreen(habit: Habit, counter: Counter?, now: () -> Instant, frame: () -> Int, onBack: () -> Unit) {
    val earned by remember(counter) { derivedStateOf { counter?.let { Badge.earned(it.elapsed(now())) } ?: 0 } }
    var chosen by rememberSaveable { mutableStateOf(Badge.entries[earned.coerceAtMost(Badge.entries.lastIndex)]) }
    val colors = MaterialTheme.colorScheme
    Page {
        TitleBar("${stringResource(R.string.badges)} · ${stringResource(habit.title)}", onBack)
        PixelCard(Modifier.semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite }) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Medal(chosen, chosen.ordinal < earned, frame, 80)
                Column(Modifier.padding(start = 16.dp)) {
                    Text(stringResource(chosen.title), style = MaterialTheme.typography.titleLarge)
                    Text(milestone(chosen), color = colors.secondary, style = MaterialTheme.typography.bodyMedium)
                    val status = when {
                        counter == null -> stringResource(R.string.badge_locked)
                        chosen.ordinal < earned ->
                            stringResource(R.string.badge_earned_at, dateTime(counter.start + chosen.threshold))
                        else -> stringResource(R.string.unlocks, dateTime(counter.start + chosen.threshold))
                    }
                    Text(status, color = colors.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                }
            }
            Text(
                stringResource(chosen.motto),
                Modifier.padding(top = 12.dp),
                style = MaterialTheme.typography.bodyLarge,
            )
        }
        for (row in Badge.entries.chunked(3)) {
            Row(Modifier.fillMaxWidth().height(IntrinsicSize.Max), Arrangement.spacedBy(8.dp)) {
                for (badge in row) {
                    val got = badge.ordinal < earned
                    val status = stringResource(if (got) R.string.badges else R.string.badge_locked)
                    Column(
                        Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .pixelFrame(
                                colors.surfaceContainer,
                                if (badge == chosen) colors.primary else colors.outlineVariant,
                            )
                            .clickable(role = Role.Button) { chosen = badge }
                            .semantics { if (!got) stateDescription = status }
                            .padding(horizontal = 8.dp, vertical = 14.dp),
                        Arrangement.spacedBy(8.dp),
                        Alignment.CenterHorizontally,
                    ) {
                        Medal(badge, got, frame, 48)
                        Text(
                            stringResource(badge.title),
                            color = if (got) colors.onSurface else colors.onSurfaceVariant,
                            textAlign = TextAlign.Center,
                            style = MaterialTheme.typography.labelSmall,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun Medal(badge: Badge, earned: Boolean, frame: () -> Int, width: Int) =
    PixelImage(MEDAL, width.dp, null) {
        if (earned) medalColor(it, Palette.tier(badge, frame())) else lockedMedalColor(it)
    }

/** Celebrates a new badge. */
@Composable
fun BadgePopup(pending: PendingBadge, frame: () -> Int, onAccept: () -> Unit, onAcceptAll: () -> Unit) = Page {
    val colors = MaterialTheme.colorScheme
    val badge = pending.badge
    OwlScene(Mood.Party, frame, Modifier.padding(top = 24.dp))
    PixelCard(border = colors.secondary) {
        Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterHorizontally) {
            Text(
                stringResource(R.string.popup_title),
                Modifier.semantics { heading() },
                color = colors.secondary,
                style = MaterialTheme.typography.titleMedium,
            )
            Medal(badge, true, frame, 112)
            Text(
                stringResource(badge.title),
                textAlign = TextAlign.Center,
                style = MaterialTheme.typography.headlineMedium,
            )
            Text(
                stringResource(R.string.popup_for, stringResource(pending.counter.habit.title), milestone(badge)),
                color = colors.onSurfaceVariant,
                textAlign = TextAlign.Center,
                style = MaterialTheme.typography.bodyMedium,
            )
            Text(stringResource(badge.motto), textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyLarge)
            if (badge == Badge.LastDose) {
                Text(
                    stringResource(R.string.popup_final),
                    color = Palette.teal,
                    textAlign = TextAlign.Center,
                    style = MaterialTheme.typography.bodyLarge,
                )
            }
        }
    }
    PixelButton(stringResource(R.string.popup_ok), onAccept, Modifier.fillMaxWidth())
    if (pending.total > 1) {
        PixelButton(
            stringResource(R.string.popup_all, pending.total), onAcceptAll, Modifier.fillMaxWidth(), ButtonKind.Plain,
        )
    }
}
