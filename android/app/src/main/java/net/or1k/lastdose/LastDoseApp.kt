package net.or1k.lastdose

import android.app.Application
import android.os.SystemClock
import android.provider.Settings as SystemSettings
import androidx.datastore.preferences.preferencesDataStore
import androidx.room.Room
import java.time.Duration
import kotlinx.coroutines.Dispatchers
import net.or1k.lastdose.data.AppDatabase
import net.or1k.lastdose.data.HistoryRepository
import net.or1k.lastdose.data.Settings
import net.or1k.lastdose.data.SyncApi
import net.or1k.lastdose.data.TrustedClock
import net.or1k.lastdose.data.httpDate
import net.or1k.lastdose.data.ntp
import okhttp3.OkHttpClient

private val Application.settingsStore by preferencesDataStore("settings")

class LastDoseApp : Application() {
    lateinit var repository: HistoryRepository
        private set
    lateinit var clock: TrustedClock
        private set
    lateinit var settings: Settings
        private set

    override fun onCreate() {
        super.onCreate()
        val io = Dispatchers.IO
        val http = OkHttpClient.Builder().callTimeout(Duration.ofSeconds(5)).build()
        settings = Settings(settingsStore)
        val db = Room.databaseBuilder(this, AppDatabase::class.java, "lastdose.db").build()
        repository = HistoryRepository(db.history(), settings, SyncApi(http, io))

        val ticks = SystemClock::elapsedRealtimeNanos
        clock = TrustedClock(
            precise = listOf("time.cloudflare.com", "time.google.com", "pool.ntp.org").map { ntp(it, io, ticks) },
            fallback = listOf("https://www.cloudflare.com", "https://www.google.com").map { httpDate(it, http, io, ticks) },
            ticks = ticks,
            boot = SystemSettings.Global.getInt(contentResolver, SystemSettings.Global.BOOT_COUNT, 0),
        )
    }
}
