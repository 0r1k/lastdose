package net.or1k.lastdose.data

import androidx.room.Dao
import androidx.room.Database
import androidx.room.Entity
import androidx.room.Query
import androidx.room.RoomDatabase
import androidx.room.Transaction
import androidx.room.Upsert
import java.time.Instant
import kotlinx.coroutines.flow.Flow

// Times are nanoseconds since 1970: other devices compare events by exact time.

@Entity(tableName = "events", primaryKeys = ["time", "habit", "kind"])
data class EventRow(
    val time: Long,
    val habit: String,
    val kind: EventKind,
    val lastedNanos: Long,
    /** The server has it. */
    val synced: Boolean,
)

@Entity(tableName = "acks", primaryKeys = ["habit", "start"])
data class AckRow(val habit: String, val start: Long, val badges: Int, val synced: Boolean)

private const val NANOS = 1_000_000_000L

fun Instant.toNanos(): Long = epochSecond * NANOS + nano

fun instantOfNanos(n: Long): Instant = Instant.ofEpochSecond(Math.floorDiv(n, NANOS), Math.floorMod(n, NANOS))

fun Event.toRow(synced: Boolean) = EventRow(time.toNanos(), habit, kind, lastedNanos, synced)

fun Ack.toRow(synced: Boolean) = AckRow(habit, start.toNanos(), badges, synced)

fun historyOf(events: List<EventRow>, acks: List<AckRow>) = History(
    events.map { Event(instantOfNanos(it.time), it.habit, it.kind, it.lastedNanos) },
    acks.map { Ack(it.habit, instantOfNanos(it.start), it.badges) },
)

@Dao
interface HistoryDao {
    @Query("SELECT * FROM events ORDER BY time")
    fun events(): Flow<List<EventRow>>

    @Query("SELECT * FROM acks")
    fun acks(): Flow<List<AckRow>>

    @Query("SELECT * FROM events")
    suspend fun allEvents(): List<EventRow>

    @Query("SELECT * FROM acks")
    suspend fun allAcks(): List<AckRow>

    @Query("SELECT (SELECT COUNT(*) FROM events WHERE NOT synced) + (SELECT COUNT(*) FROM acks WHERE NOT synced)")
    fun unsyncedCount(): Flow<Int>

    @Upsert
    suspend fun putEvents(rows: List<EventRow>)

    @Upsert
    suspend fun putAcks(rows: List<AckRow>)

    @Transaction
    suspend fun history(): History = historyOf(allEvents(), allAcks())

    /** Adds local changes, which are based on what is stored right now. */
    @Transaction
    suspend fun change(f: (History) -> History) {
        val before = history()
        val known = before.events.map { it.id }.toSet()
        val added = f(before)
        putEvents(added.events.filter { it.id !in known }.map { it.toRow(synced = false) })
        putAcks(added.acks.filter { it !in before.acks }.map { it.toRow(synced = false) })
    }

    /**
     * Merges the server's history. Only what the server has counts as synced, so
     * changes made during the exchange, or lost by the server, are sent again.
     */
    @Transaction
    suspend fun applyServer(server: History) {
        val merged = history().merge(server)
        val events = server.events.map { it.id }.toSet()
        val acks = server.acks.toSet()
        putEvents(merged.events.map { it.toRow(synced = it.id in events) })
        putAcks(merged.acks.map { it.toRow(synced = it in acks) })
    }
}

@Database(entities = [EventRow::class, AckRow::class], version = 1)
abstract class AppDatabase : RoomDatabase() {
    abstract fun history(): HistoryDao
}
