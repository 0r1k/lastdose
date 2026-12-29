package net.or1k.lastdose.ui

import androidx.compose.runtime.Immutable
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import java.time.Instant
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.flow.merge
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import net.or1k.lastdose.data.Badge
import net.or1k.lastdose.data.Counter
import net.or1k.lastdose.data.Habit
import net.or1k.lastdose.data.History
import net.or1k.lastdose.data.HistoryRepository
import net.or1k.lastdose.data.Settings
import net.or1k.lastdose.data.SyncCode
import net.or1k.lastdose.data.SyncError
import net.or1k.lastdose.data.SyncException
import net.or1k.lastdose.data.SyncStatus
import net.or1k.lastdose.data.TrustedClock

/** How often changes from other devices are looked for. */
private val SYNC_EVERY = 20.seconds
private val CLOCK_EVERY = 10.minutes
private val CLOCK_RETRY = 10.seconds

enum class ConnectState { Idle, Checking, BadCode, Unreachable, Rejected, Unexpected }

@Immutable
data class UiState(
    /** Null while the database is being read. */
    val history: History? = null,
    val timeOffline: Boolean = false,
    /** Host of the sync server, null when not connected. */
    val server: String? = null,
    val sync: SyncStatus = SyncStatus(),
    val connect: ConnectState = ConnectState.Idle,
)

class MainViewModel(
    private val repository: HistoryRepository,
    private val clock: TrustedClock,
    private val settings: Settings,
) : ViewModel() {
    private val timeOffline = MutableStateFlow(false)
    private val connect = MutableStateFlow(ConnectState.Idle)

    val state: StateFlow<UiState> = combine(
        repository.history, timeOffline, repository.syncCode, repository.status, connect,
    ) { history, offline, code, status, connect ->
        UiState(history, offline, code?.url?.host, status, connect)
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5000), UiState())

    /** The network time, or null when it is not known yet. */
    fun now(): Instant? = clock.now()

    /** Keeps the clock and the counters up to date while the app is visible. */
    suspend fun keepFresh() = coroutineScope {
        launch {
            settings.anchor()?.let(clock::restore)
            while (true) {
                delay(if (syncClock()) CLOCK_EVERY else CLOCK_RETRY)
            }
        }
        launch {
            // Local changes and a new server start an exchange at once.
            merge(repository.syncCode, repository.unsyncedCount.filter { it > 0 }).collectLatest {
                while (true) {
                    repository.sync()
                    delay(SYNC_EVERY)
                }
            }
        }
    }

    fun retryClock() {
        timeOffline.value = false
        viewModelScope.launch { syncClock() }
    }

    private suspend fun syncClock(): Boolean {
        val ok = clock.sync()
        if (ok) clock.anchor.value?.let { settings.setAnchor(it) }
        timeOffline.value = !ok
        return ok
    }

    fun start(habit: Habit) = withNow { repository.start(habit, it) }

    fun relapse(habit: Habit) = withNow { repository.relapse(habit, it) }

    fun acknowledge(counter: Counter, badges: Int) {
        viewModelScope.launch { repository.acknowledge(counter, badges) }
    }

    fun acknowledgeAll() = withNow { now ->
        val history = state.value.history ?: return@withNow
        Habit.entries.mapNotNull(history::counter).forEach {
            repository.acknowledge(it, Badge.earned(it.elapsed(now)))
        }
    }

    private fun withNow(f: suspend (Instant) -> Unit) {
        val now = clock.now() ?: return
        viewModelScope.launch { f(now) }
    }

    fun connect(text: String) {
        val code = SyncCode.parse(text)
        if (code == null) {
            connect.value = ConnectState.BadCode
            return
        }
        connect.value = ConnectState.Checking
        viewModelScope.launch {
            connect.value = try {
                repository.connect(code)
                ConnectState.Idle
            } catch (e: SyncException) {
                when (e.error) {
                    SyncError.Unreachable -> ConnectState.Unreachable
                    SyncError.Rejected -> ConnectState.Rejected
                    SyncError.Unexpected -> ConnectState.Unexpected
                }
            }
        }
    }

    fun disconnect() {
        viewModelScope.launch { repository.disconnect() }
    }
}
