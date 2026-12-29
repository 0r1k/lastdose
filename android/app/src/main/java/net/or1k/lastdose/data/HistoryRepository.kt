package net.or1k.lastdose.data

import java.time.Duration
import java.time.Instant
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** How the last exchange went; null error with [done] means everything is synced. */
data class SyncStatus(val done: Boolean = false, val error: SyncError? = null)

/**
 * The counters. Room is the source of truth and works without a network; the
 * server only merges histories. Merging two sets of events never conflicts, see
 * [History.merge].
 */
class HistoryRepository(
    private val dao: HistoryDao,
    private val settings: Settings,
    private val api: SyncApi,
) {
    val history: Flow<History> = combine(dao.events(), dao.acks(), ::historyOf)
    val unsyncedCount: Flow<Int> = dao.unsyncedCount()
    val syncCode: Flow<SyncCode?> = settings.syncCode

    private val _status = MutableStateFlow(SyncStatus())
    val status: StateFlow<SyncStatus> = _status

    private val exchange = Mutex()

    suspend fun start(habit: Habit, now: Instant) = dao.change { h ->
        // It may have been started on another device while the dialog was open.
        if (h.counter(habit) != null) return@change History()
        History(listOf(Event(h.eventTime(habit, now), habit.id, EventKind.Start)))
    }

    /** Wipes the counter and its badges. Only the log stays. */
    suspend fun relapse(habit: Habit, now: Instant) = dao.change { h ->
        val counter = h.counter(habit) ?: return@change History()
        val time = h.eventTime(habit, now)
        val lasted = Duration.between(counter.start, time).toNanos()
        History(
            listOf(
                Event(time, habit.id, EventKind.Relapse),
                Event(time, habit.id, EventKind.Reset, lasted),
            ),
        )
    }

    /** Marks the first [badges] badges of a counter as seen. */
    suspend fun acknowledge(counter: Counter, badges: Int) = dao.change { h ->
        val seen = h.counter(counter.habit)?.takeIf { it.start == counter.start }?.seenBadges
        if (seen == null || seen >= badges) return@change History()
        History(acks = listOf(Ack(counter.habit.id, counter.start, badges)))
    }

    /** Checks the code with the server and saves it. */
    suspend fun connect(code: SyncCode) {
        api.poll(code, "", 0)
        settings.setSyncCode(code)
    }

    suspend fun disconnect() {
        settings.setSyncCode(null)
        _status.value = SyncStatus()
    }

    /** Sends local changes or, if there are none, asks for news. */
    suspend fun sync() = exchange.withLock {
        val code = settings.syncCode.first() ?: return@withLock
        val known = settings.server()
        val result = try {
            val reply = if (known == null || dao.unsyncedCount().first() > 0) {
                api.sync(code, dao.history())
            } else {
                api.poll(code, known.serverId, known.revision)
            }
            reply.history?.let { dao.applyServer(it) }
            settings.setServer(code, ServerRevision(reply.serverId, reply.revision))
            SyncStatus(done = true)
        } catch (e: SyncException) {
            SyncStatus(error = e.error)
        }
        // A disconnect during the exchange wins.
        if (settings.syncCode.first() == code) _status.value = result
    }
}
