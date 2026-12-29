package net.or1k.lastdose.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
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
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import java.time.Duration
import java.time.Instant
import kotlin.math.floor
import net.or1k.lastdose.R
import net.or1k.lastdose.data.Badge
import net.or1k.lastdose.data.Counter
import net.or1k.lastdose.data.EventKind
import net.or1k.lastdose.data.Habit
import net.or1k.lastdose.data.History
import net.or1k.lastdose.data.LogLine
import net.or1k.lastdose.data.log

private const val LOG_LINES = 4

@Composable
fun CountersScreen(
    state: UiState,
    history: History,
    habit: Habit,
    now: () -> Instant,
    frame: () -> Int,
    onPick: (Habit) -> Unit,
    onStart: () -> Unit,
    onRelapse: () -> Unit,
    onBadges: () -> Unit,
    onSync: () -> Unit,
) {
    val counter = history.counter(habit)
    var asking by rememberSaveable { mutableStateOf(false) }
    Page {
        Header(state, onSync)
        HabitTabs(history, habit, onPick)
        OwlScene(if (counter == null) Mood.Asleep else Mood.Idle, frame)
        if (counter == null) {
            PixelCard {
                Label(stringResource(R.string.not_tracking))
                Spacer(Modifier.height(8.dp))
                Text(stringResource(R.string.not_tracking_text), style = MaterialTheme.typography.bodyLarge)
                Spacer(Modifier.height(12.dp))
                PixelButton(stringResource(R.string.start_counter), { asking = true }, Modifier.fillMaxWidth())
            }
        } else {
            TimerCard(counter, now)
            NextBadgeCard(counter, now, frame)
            BadgeRow(counter, now, frame, onBadges)
        }
        LogCard(history, habit, now, frame)
        if (counter != null) {
            PixelButton(
                stringResource(R.string.i_relapsed), { asking = true }, Modifier.fillMaxWidth(), ButtonKind.Plain,
            )
        }
    }
    if (asking) {
        val title = stringResource(habit.title)
        if (counter == null) {
            AskDialog(
                stringResource(R.string.start_title), stringResource(R.string.start_text, title),
                stringResource(R.string.start_yes), stringResource(R.string.cancel), danger = false,
                onYes = onStart, onClose = { asking = false },
            )
        } else {
            AskDialog(
                stringResource(R.string.relapse_title), stringResource(R.string.relapse_text, title),
                stringResource(R.string.relapse_yes), stringResource(R.string.relapse_no), danger = true,
                onYes = onRelapse, onClose = { asking = false },
            )
        }
    }
}

@Composable
fun Label(text: String, modifier: Modifier = Modifier) = Text(
    text.uppercase(),
    modifier.semantics { heading() },
    color = MaterialTheme.colorScheme.onSurfaceVariant,
    style = MaterialTheme.typography.labelMedium,
)

@Composable
private fun Header(state: UiState, onSync: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val error = state.sync.error
    val (color, text) = when {
        state.server == null -> colors.onSurfaceVariant to stringResource(R.string.sync_off)
        error != null -> Palette.warn to errorText(error)
        state.sync.done -> Palette.good to stringResource(R.string.sync_ok)
        else -> Palette.warn to stringResource(R.string.sync_wait)
    }
    Column {
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            Text(
                stringResource(R.string.logo),
                Modifier.pixelFrame(colors.primary, colors.primary).padding(horizontal = 12.dp, vertical = 6.dp),
                color = colors.onPrimary,
                style = MaterialTheme.typography.titleMedium,
            )
            val label = stringResource(R.string.settings)
            Box(
                Modifier.size(48.dp).clickable(onClickLabel = label, role = Role.Button, onClick = onSync),
                Alignment.Center,
            ) {
                PixelImage(CLOUD, 30.dp, "$label: $text") { if (it == '#') color else null }
            }
        }
        if (error != null) Note("$text. ${stringResource(R.string.sync_pending)}")
        if (state.timeOffline) Note(stringResource(R.string.offline_time))
    }
}

@Composable
private fun Note(text: String) =
    Text(text, Modifier.padding(top = 4.dp), color = Palette.warn, style = MaterialTheme.typography.bodyMedium)

@Composable
private fun HabitTabs(history: History, selected: Habit, onPick: (Habit) -> Unit) {
    val colors = MaterialTheme.colorScheme
    Column(Modifier.selectableGroup(), Arrangement.spacedBy(8.dp)) {
        for (row in Habit.entries.chunked(3)) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                for (habit in row) {
                    val on = habit == selected
                    val tracked = history.counter(habit) != null
                    val status = stringResource(if (tracked) R.string.tracked else R.string.not_tracked)
                    val fill = if (on) colors.primary else colors.surfaceContainerHigh
                    Column(
                        Modifier
                            .weight(1f)
                            .heightIn(min = 52.dp)
                            .pixelFrame(fill, fill)
                            .selectable(on, role = Role.Tab) { onPick(habit) }
                            .semantics { stateDescription = status }
                            .padding(horizontal = 6.dp, vertical = 8.dp),
                        Arrangement.spacedBy(4.dp, Alignment.CenterVertically),
                        Alignment.CenterHorizontally,
                    ) {
                        Text(
                            stringResource(habit.title),
                            color = if (on) colors.onPrimary else colors.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            style = MaterialTheme.typography.labelMedium,
                        )
                        // A lit lamp for a running counter.
                        val lamp = when {
                            !tracked -> colors.outline
                            on -> colors.onPrimary
                            else -> Palette.teal
                        }
                        Canvas(Modifier.size(18.dp, 4.dp)) { drawRect(lamp) }
                    }
                }
            }
        }
    }
}

@Composable
private fun TimerCard(counter: Counter, now: () -> Instant) {
    // Redraw once a second, not on every frame.
    val seconds by remember(counter) { derivedStateOf { counter.elapsed(now()).seconds } }
    val elapsed = Duration.ofSeconds(seconds)
    val spoken = stringResource(R.string.time_spoken, elapsed.toDays(), elapsed.toHours() % 24, elapsed.toMinutes() % 60)
    PixelCard {
        Label(stringResource(counter.habit.free))
        Spacer(Modifier.height(12.dp))
        Column(Modifier.clearAndSetSemantics { contentDescription = spoken }) {
            Row(verticalAlignment = Alignment.Bottom) {
                Digits(elapsed.toDays().toString(), 44.dp)
                Text(
                    stringResource(R.string.days),
                    Modifier.padding(start = 12.dp),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    style = MaterialTheme.typography.titleLarge,
                )
            }
            Spacer(Modifier.height(16.dp))
            Digits(hms(elapsed, "|"), null, Modifier.fillMaxWidth())
            Spacer(Modifier.height(6.dp))
            Row(Modifier.fillMaxWidth()) {
                for (unit in listOf(R.string.hours, R.string.minutes, R.string.seconds)) {
                    Text(
                        stringResource(unit),
                        Modifier.weight(1f),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        textAlign = TextAlign.Center,
                        style = MaterialTheme.typography.labelSmall,
                    )
                }
            }
        }
        Spacer(Modifier.height(10.dp))
        Text(
            stringResource(R.string.since, dateTime(counter.start)),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodyMedium,
        )
    }
}

/** Big pixel digits: [height] tall, or as wide as the parent when it is null. */
@Composable
private fun Digits(text: String, height: Dp?, modifier: Modifier = Modifier) {
    val art = digits(text)
    val columns = art[0].length
    val color = MaterialTheme.colorScheme.tertiary
    val line = MaterialTheme.colorScheme.outline
    val size = if (height != null) Modifier.size(height / 5 * columns, height) else Modifier.height(56.dp)
    Canvas(modifier.then(size)) {
        val cell = floor(minOf(this.size.width / columns, this.size.height / 5))
        // Dividers stand between equal thirds, so the labels below stay centered.
        val left = floor((this.size.width - cell * columns) / 2)
        sprite(art, cell, Offset(left, 0f)) { if (it == '#') color else null }
        text.forEachIndexed { i, c ->
            if (c == '|') {
                val x = left + art[0].indices.filter { art[0][it] == '|' }[text.take(i).count { it == '|' }] * cell
                val w = floor(cell / 3)
                drawRect(line, Offset(x + (cell - w) / 2, 0f), Size(w, cell * 5))
            }
        }
    }
}

@Composable
private fun NextBadgeCard(counter: Counter, now: () -> Instant, frame: () -> Int) {
    val seconds by remember(counter) { derivedStateOf { counter.elapsed(now()).seconds } }
    val elapsed = Duration.ofSeconds(seconds)
    val next = Badge.entries.getOrNull(Badge.earned(elapsed))
    PixelCard {
        Label(stringResource(R.string.next_badge))
        Spacer(Modifier.height(8.dp))
        if (next == null) {
            Text(stringResource(R.string.all_badges_earned), style = MaterialTheme.typography.bodyLarge)
            return@PixelCard
        }
        val progress = Badge.progress(elapsed)
        Row(verticalAlignment = Alignment.CenterVertically) {
            PixelImage(MEDAL, 48.dp, null) { medalColor(it, Palette.tier(next, frame())) }
            Column(Modifier.padding(start = 14.dp)) {
                Text(stringResource(next.title), style = MaterialTheme.typography.titleMedium)
                Text(
                    "${milestone(next)} · ${floor(progress * 100).toInt()}%",
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
        }
        Spacer(Modifier.height(12.dp))
        PixelBar(progress, Modifier.fillMaxWidth().height(14.dp))
        Spacer(Modifier.height(8.dp))
        Text(stringResource(R.string.to_go, compact(next.threshold - elapsed)), style = MaterialTheme.typography.bodyLarge)
        Text(
            stringResource(R.string.unlocks, dateTime(counter.start + next.threshold)),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodyMedium,
        )
    }
}

@Composable
private fun BadgeRow(counter: Counter, now: () -> Instant, frame: () -> Int, onClick: () -> Unit) {
    val earned by remember(counter) { derivedStateOf { Badge.earned(counter.elapsed(now())) } }
    val off = MaterialTheme.colorScheme.outlineVariant
    PixelCard(
        Modifier.clickable(onClickLabel = stringResource(R.string.open_badges), role = Role.Button, onClick = onClick),
    ) {
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
            Label(stringResource(R.string.badges))
            Text(
                stringResource(R.string.badges_count, earned, Badge.entries.size),
                color = MaterialTheme.colorScheme.secondary,
                style = MaterialTheme.typography.labelMedium,
            )
        }
        Spacer(Modifier.height(10.dp))
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
            for (badge in Badge.entries) {
                PixelImage(STAR, 18.dp, null) {
                    if (it != '#') null else if (badge.ordinal < earned) Palette.tier(badge, frame()) else off
                }
            }
        }
    }
}

@Composable
private fun LogCard(history: History, habit: Habit, now: () -> Instant, frame: () -> Int) {
    val earned by remember(history, habit) {
        derivedStateOf { history.counter(habit)?.let { Badge.earned(it.elapsed(now())) } ?: 0 }
    }
    val lines = remember(history, habit, earned) { history.log(habit, now()) }
    if (lines.isEmpty()) return
    var all by rememberSaveable(habit) { mutableStateOf(false) }
    PixelCard {
        Label(stringResource(R.string.log))
        for (line in if (all) lines else lines.take(LOG_LINES)) {
            val (color, text) = describe(line, frame)
            Row(Modifier.padding(top = 10.dp).semantics(mergeDescendants = true) {}) {
                Canvas(Modifier.padding(top = 6.dp).size(8.dp)) { drawRect(color()) }
                Column(Modifier.padding(start = 12.dp)) {
                    Text(text, style = MaterialTheme.typography.bodyLarge)
                    Text(
                        dateTimeSeconds(line.time),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        style = MaterialTheme.typography.labelSmall,
                    )
                }
            }
        }
        val more = lines.size - LOG_LINES
        if (more > 0) {
            Box(
                Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(role = Role.Button) { all = !all },
                Alignment.CenterStart,
            ) {
                Text(
                    if (all) stringResource(R.string.log_less) else stringResource(R.string.log_more, more),
                    color = MaterialTheme.colorScheme.primary,
                    style = MaterialTheme.typography.labelMedium,
                )
            }
        }
    }
}

@Composable
private fun describe(line: LogLine, frame: () -> Int): Pair<() -> Color, String> {
    val bad = MaterialTheme.colorScheme.error
    return when (line) {
        is LogLine.Earned -> Pair(
            { Palette.tier(line.badge, frame()) },
            stringResource(R.string.log_badge, stringResource(line.badge.title)),
        )
        is LogLine.Happened -> when (line.event.kind) {
            EventKind.Start -> Pair({ Palette.good }, stringResource(R.string.log_started))
            EventKind.Relapse -> Pair({ bad }, stringResource(R.string.log_relapse))
            EventKind.Reset -> Pair(
                { Palette.warn },
                stringResource(R.string.log_reset, compact(Duration.ofNanos(line.event.lastedNanos))),
            )
        }
    }
}

@Composable
private fun AskDialog(
    title: String, text: String, yes: String, no: String, danger: Boolean, onYes: () -> Unit, onClose: () -> Unit,
) = Dialog(onClose) {
    val colors = MaterialTheme.colorScheme
    PixelCard(border = if (danger) colors.error else colors.primary) {
        Text(
            title,
            Modifier.semantics { heading() },
            color = colors.onSurface,
            style = MaterialTheme.typography.titleLarge,
        )
        Text(
            text,
            Modifier.padding(vertical = 14.dp),
            color = colors.onSurface,
            style = MaterialTheme.typography.bodyLarge,
        )
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            val confirm = @Composable {
                PixelButton(
                    yes,
                    {
                        onYes()
                        onClose()
                    },
                    Modifier.fillMaxWidth(),
                    if (danger) ButtonKind.Danger else ButtonKind.Primary,
                )
            }
            if (!danger) confirm()
            // The safe answer of a dangerous question stands out and comes first.
            PixelButton(no, onClose, Modifier.fillMaxWidth(), if (danger) ButtonKind.Primary else ButtonKind.Plain)
            if (danger) confirm()
        }
    }
}
