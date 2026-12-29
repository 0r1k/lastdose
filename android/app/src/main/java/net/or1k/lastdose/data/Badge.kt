package net.or1k.lastdose.data

import androidx.annotation.StringRes
import java.time.Duration
import java.time.Instant
import net.or1k.lastdose.R

/** The ladder of badges: 24 hours for the first one, then each step doubles. */
enum class Badge(@StringRes val title: Int, @StringRes val motto: Int) {
    DayOne(R.string.badge_1, R.string.motto_1),
    SecondWind(R.string.badge_2, R.string.motto_2),
    ThroughTheFog(R.string.badge_3, R.string.motto_3),
    ForgedInSilence(R.string.badge_4, R.string.motto_4),
    MasterOfMornings(R.string.badge_5, R.string.motto_5),
    OneMoonClean(R.string.badge_6, R.string.motto_6),
    RootsRunDeep(R.string.badge_7, R.string.motto_7),
    TheQuietStrength(R.string.badge_8, R.string.motto_8),
    NewDefault(R.string.badge_9, R.string.motto_9),
    TheStrangerIWas(R.string.badge_10, R.string.motto_10),
    TheLongRoadHome(R.string.badge_11, R.string.motto_11),
    LastDose(R.string.badge_12, R.string.motto_12);

    val threshold: Duration get() = Duration.ofHours(24L shl ordinal)

    companion object {
        /** How many badges are earned after [elapsed]. */
        fun earned(elapsed: Duration): Int = entries.count { elapsed >= it.threshold }

        /** Progress from the previous badge to the next one, 0 to 1. */
        fun progress(elapsed: Duration): Float {
            val n = earned(elapsed)
            val next = entries.getOrNull(n) ?: return 1f
            val from = if (n == 0) Duration.ZERO else entries[n - 1].threshold
            return ((elapsed - from).toMillis().toDouble() / (next.threshold - from).toMillis()).toFloat()
        }
    }
}

/** A line of the log: an event or a badge earned between events. */
sealed interface LogLine {
    val time: Instant

    data class Happened(val event: Event) : LogLine {
        override val time get() = event.time
    }

    data class Earned(val badge: Badge, override val time: Instant) : LogLine
}

/** The log of a habit, newest first. Badges are derived from the runs. */
fun History.log(habit: Habit, now: Instant): List<LogLine> {
    val badges = runs(habit).flatMap { run ->
        val lasted = Duration.between(run.start, run.end ?: now)
        Badge.entries.take(Badge.earned(lasted)).map { LogLine.Earned(it, run.start + it.threshold) }
    }
    // The sort is stable, so a badge earned at the moment of a relapse stays below it.
    return (badges + of(habit).map { LogLine.Happened(it) }).sortedBy { it.time }.reversed()
}
