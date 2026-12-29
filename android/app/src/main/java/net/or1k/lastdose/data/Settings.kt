package net.or1k.lastdose.data

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.core.longPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map

/** What this device last heard from the server. */
data class ServerRevision(val serverId: String, val revision: Long)

/** Small values that belong to this device only. */
class Settings(private val store: DataStore<Preferences>) {
    private val code = stringPreferencesKey("sync_code")
    private val serverId = stringPreferencesKey("server_id")
    private val revision = longPreferencesKey("revision")
    private val anchorTime = longPreferencesKey("anchor_time")
    private val anchorTicks = longPreferencesKey("anchor_ticks")
    private val anchorBoot = intPreferencesKey("anchor_boot")

    val syncCode: Flow<SyncCode?> =
        store.data.map { p -> p[code]?.let(SyncCode::parse) }.distinctUntilChanged()

    /** Null disconnects. The next exchange starts from scratch. */
    suspend fun setSyncCode(value: SyncCode?) {
        store.edit {
            if (value == null) it.remove(code) else it[code] = value.text
            it.remove(serverId)
            it.remove(revision)
        }
    }

    suspend fun server(): ServerRevision? = store.data.first().let { p ->
        ServerRevision(p[serverId] ?: return null, p[revision] ?: return null)
    }

    /** Remembers the revision unless the code was changed during the exchange. */
    suspend fun setServer(from: SyncCode, value: ServerRevision) {
        store.edit {
            if (it[code] == from.text) {
                it[serverId] = value.serverId
                it[revision] = value.revision
            }
        }
    }

    suspend fun anchor(): Anchor? = store.data.first().let { p ->
        Anchor(
            instantOfNanos(p[anchorTime] ?: return null),
            p[anchorTicks] ?: return null,
            p[anchorBoot] ?: return null,
        )
    }

    suspend fun setAnchor(a: Anchor) {
        store.edit {
            it[anchorTime] = a.time.toNanos()
            it[anchorTicks] = a.ticks
            it[anchorBoot] = a.boot
        }
    }
}
