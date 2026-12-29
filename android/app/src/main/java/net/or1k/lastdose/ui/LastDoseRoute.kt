package net.or1k.lastdose.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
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
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import java.time.Instant
import net.or1k.lastdose.R
import net.or1k.lastdose.data.Badge
import net.or1k.lastdose.data.Counter
import net.or1k.lastdose.data.Habit
import net.or1k.lastdose.data.History
import net.or1k.lastdose.data.SyncError

private enum class Screen { Counters, Badges, Sync }

@Composable
fun LastDoseRoute(model: MainViewModel) {
    val state by model.state.collectAsStateWithLifecycle()
    val now = rememberNow(model::now)
    val frame = rememberFrame()
    var screen by rememberSaveable { mutableStateOf(Screen.Counters) }
    var picked by rememberSaveable { mutableStateOf<Habit?>(null) }
    BackHandler(screen != Screen.Counters) { screen = Screen.Counters }

    val history = state.history
    val timeKnown by remember { derivedStateOf { now.value != null } }
    Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)) {
        if (screen == Screen.Sync) {
            SyncScreen(state, model::connect, model::disconnect, onBack = { screen = Screen.Counters })
            return@Box
        }
        if (history == null) return@Box // the database answers within a moment
        if (!timeKnown) {
            ClockScreen(state.timeOffline, frame::value, model::retryClock)
            return@Box
        }
        val time = { now.value ?: Instant.EPOCH }
        val popup by remember(history) { derivedStateOf { pendingBadge(history, time()) } }
        val habit = picked ?: Habit.entries.firstOrNull { history.counter(it) != null } ?: Habit.Smoking
        val badge = popup
        when {
            badge != null -> BadgePopup(
                badge, frame::value,
                onAccept = {
                    picked = badge.counter.habit
                    model.acknowledge(badge.counter, badge.badge.ordinal + 1)
                },
                onAcceptAll = model::acknowledgeAll,
            )
            screen == Screen.Badges -> BadgesScreen(
                habit, history.counter(habit), time, frame::value, onBack = { screen = Screen.Counters },
            )
            else -> CountersScreen(
                state, history, habit, time, frame::value,
                onPick = { picked = it },
                onStart = { model.start(habit) },
                onRelapse = { model.relapse(habit) },
                onBadges = { screen = Screen.Badges },
                onSync = { screen = Screen.Sync },
            )
        }
    }
}

/** An earned badge the user has not seen yet; [total] of them are waiting. */
data class PendingBadge(val counter: Counter, val badge: Badge, val total: Int)

fun pendingBadge(history: History, now: Instant): PendingBadge? {
    val waiting = Habit.entries.mapNotNull(history::counter).flatMap { counter ->
        Badge.entries.take(Badge.earned(counter.elapsed(now))).drop(counter.seenBadges).map { counter to it }
    }
    val (counter, badge) = waiting.firstOrNull() ?: return null
    return PendingBadge(counter, badge, waiting.size)
}

/** A scrolling page that stays readable on wide screens. */
@Composable
fun Page(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Box(Modifier.fillMaxSize().safeDrawingPadding().imePadding(), Alignment.TopCenter) {
        Column(
            modifier.widthIn(max = 560.dp).fillMaxWidth().verticalScroll(rememberScrollState()).padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
            content = content,
        )
    }
}

@Composable
fun TitleBar(title: String, onBack: () -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Box(
            Modifier.size(48.dp).clickable(role = Role.Button, onClick = onBack),
            Alignment.Center,
        ) {
            val color = MaterialTheme.colorScheme.onSurface
            PixelImage(ARROW_BACK, 21.dp, stringResource(R.string.back)) { if (it == '#') color else null }
        }
        Text(title, Modifier.semantics { heading() }, style = MaterialTheme.typography.titleLarge)
    }
}

/** Shown until the network time is known, because no other time is trusted. */
@Composable
private fun ClockScreen(failed: Boolean, frame: () -> Int, onRetry: () -> Unit) = Page {
    Spacer(Modifier.height(48.dp))
    OwlScene(Mood.Asleep, frame)
    val text = MaterialTheme.typography
    Text(
        stringResource(if (failed) R.string.time_failed else R.string.time_syncing),
        Modifier.fillMaxWidth(),
        color = if (failed) Palette.warn else MaterialTheme.colorScheme.onSurface,
        textAlign = TextAlign.Center,
        style = text.titleMedium,
    )
    Text(
        stringResource(R.string.time_why),
        Modifier.fillMaxWidth(),
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        textAlign = TextAlign.Center,
        style = text.bodyMedium,
    )
    if (failed) PixelButton(stringResource(R.string.retry), onRetry, Modifier.fillMaxWidth().heightIn(min = 52.dp))
}

@Composable
fun errorText(e: SyncError): String = stringResource(
    when (e) {
        SyncError.Unreachable -> R.string.error_unreachable
        SyncError.Rejected -> R.string.error_rejected
        SyncError.Unexpected -> R.string.error_unexpected
    },
)
