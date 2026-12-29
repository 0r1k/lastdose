package net.or1k.lastdose.data

import java.time.Duration
import java.time.Instant
import kotlinx.serialization.EncodeDefault
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.KSerializer
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.descriptors.PrimitiveKind
import kotlinx.serialization.descriptors.PrimitiveSerialDescriptor
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder

// The event history shared by all devices. It mirrors rust/core: devices
// exchange sets of events, a merge is a union, and every device derives its
// counters from the events.

/** The order decides between events of one moment. */
@Serializable
enum class EventKind {
    @SerialName("relapse") Relapse,
    @SerialName("reset") Reset,
    @SerialName("start") Start,
}

object InstantSerializer : KSerializer<Instant> {
    override val descriptor = PrimitiveSerialDescriptor("Instant", PrimitiveKind.STRING)
    override fun serialize(encoder: Encoder, value: Instant) = encoder.encodeString(value.toString())
    override fun deserialize(decoder: Decoder): Instant = Instant.parse(decoder.decodeString())
}

@Serializable
data class Event(
    @Serializable(InstantSerializer::class) val time: Instant,
    val habit: String,
    val kind: EventKind,
    /** How long the wiped counter ran, for [EventKind.Reset]. */
    @SerialName("lasted_ns") val lastedNanos: Long = 0,
) {
    /** Events with equal ids are the same event. */
    val id get() = Triple(time, habit, kind)
}

/** How many badge popups were accepted in the run that began at [start]. */
@Serializable
data class Ack(
    val habit: String,
    @Serializable(InstantSerializer::class) val start: Instant,
    val badges: Int,
)

/** A period of counting; [end] is null while the counter runs. */
data class Run(val start: Instant, val end: Instant?)

@OptIn(ExperimentalSerializationApi::class)
@Serializable
data class History(
    @EncodeDefault val events: List<Event> = emptyList(),
    @EncodeDefault val acks: List<Ack> = emptyList(),
) {
    /** Everything known to either side; the order of merges does not matter. */
    fun merge(other: History) = History(
        events = (events + other.events).distinctBy { it.id }
            .sortedWith(compareBy({ it.time }, { it.kind }, { it.habit })),
        acks = (acks + other.acks).groupBy { it.habit to it.start }
            .map { (_, same) -> same.maxBy { it.badges } }
            .sortedWith(compareBy({ it.habit }, { it.start })),
    )

    fun of(habit: Habit): List<Event> =
        events.filter { it.habit == habit.id }.sortedWith(compareBy({ it.time }, { it.kind }))

    /**
     * The runs of a habit, oldest first. A start while the counter already runs
     * changes nothing: if two devices started it apart, the earlier start is true.
     */
    fun runs(habit: Habit): List<Run> {
        val runs = mutableListOf<Run>()
        for (e in of(habit)) {
            val running = runs.lastOrNull()?.takeIf { it.end == null }
            when {
                e.kind == EventKind.Start && running == null -> runs += Run(e.time, null)
                e.kind == EventKind.Reset && running != null -> runs[runs.lastIndex] = running.copy(end = e.time)
            }
        }
        return runs
    }

    /** The running counter of a habit, or null when it is not tracked. */
    fun counter(habit: Habit): Counter? {
        val start = runs(habit).lastOrNull()?.takeIf { it.end == null }?.start ?: return null
        val seen = acks.find { it.habit == habit.id && it.start == start }?.badges ?: 0
        return Counter(habit, start, seen)
    }

    /**
     * The time for a new event. Network time may step back a little between two
     * syncs, but the order of events must stay as they happened.
     */
    fun eventTime(habit: Habit, now: Instant): Instant {
        val last = of(habit).lastOrNull()?.time ?: return now
        return maxOf(now, last.plusNanos(1))
    }
}

/** A running counter and how many of its badges the user has already seen. */
data class Counter(val habit: Habit, val start: Instant, val seenBadges: Int) {
    fun elapsed(now: Instant): Duration = Duration.between(start, now).coerceAtLeast(Duration.ZERO)
}

/** The server's answer to every request. */
@Serializable
data class Reply(
    @SerialName("server_id") val serverId: String,
    val revision: Long,
    /** Absent when this device is up to date. */
    val history: History? = null,
)
