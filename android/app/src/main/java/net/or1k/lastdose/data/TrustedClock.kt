package net.or1k.lastdose.data

import java.io.IOException
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.nio.ByteBuffer
import java.time.Duration
import java.time.Instant
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.time.format.DateTimeParseException
import kotlin.random.Random
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.runInterruptible
import okhttp3.OkHttpClient
import okhttp3.Request

/** The network said it was [time] when the ticks of this [boot] showed [ticks]. */
data class Anchor(val time: Instant, val ticks: Long, val boot: Int)

/** Tells the network time that belongs to `ticks() == 0`. */
fun interface TimeSource {
    suspend fun bootTime(): Instant
}

/**
 * The only source of time. The system clock can be changed by hand and is never
 * trusted: time comes from the network and is carried on by a counter that also
 * runs in sleep. An anchor stays valid until the phone reboots.
 */
class TrustedClock(
    private val precise: List<TimeSource>,
    private val fallback: List<TimeSource>,
    private val ticks: () -> Long,
    private val boot: Int,
) {
    private val _anchor = MutableStateFlow<Anchor?>(null)
    val anchor: StateFlow<Anchor?> = _anchor

    fun now(): Instant? = _anchor.value?.let { it.time.plusNanos(ticks() - it.ticks) }

    /** Takes a saved anchor if the phone has not rebooted since. */
    fun restore(saved: Anchor) {
        if (saved.boot == boot && saved.ticks <= ticks()) _anchor.compareAndSet(null, saved)
    }

    /** The median of the answers, so that one lying server cannot move the clock. */
    suspend fun sync(): Boolean {
        val bootTime = ask(precise).ifEmpty { ask(fallback) }.sorted().let { it.getOrNull(it.size / 2) }
            ?: return false
        val t = ticks()
        _anchor.value = Anchor(bootTime.plusNanos(t), t, boot)
        return true
    }

    private suspend fun ask(sources: List<TimeSource>): List<Instant> = coroutineScope {
        sources.map { source ->
            async {
                try {
                    source.bootTime()
                } catch (_: IOException) {
                    null
                }
            }
        }.awaitAll().filterNotNull()
    }
}

private const val NTP_PORT = 123
private const val NTP_SIZE = 48
private const val NTP_TRANSMIT = 40
private const val SECONDS_1900_TO_1970 = 2_208_988_800L

private fun ByteBuffer.ntpTime(at: Int): Instant {
    val seconds = getInt(at).toLong() and 0xFFFFFFFFL
    val fraction = getInt(at + 4).toLong() and 0xFFFFFFFFL
    // Seconds below 2^31 belong to the era that begins in 2036.
    val era = if (seconds < 0x80000000L) 1L shl 32 else 0
    return Instant.ofEpochSecond(era + seconds - SECONDS_1900_TO_1970, (fraction * 1_000_000_000L) ushr 32)
}

/** Asks a time server (SNTP, RFC 4330). */
fun ntp(host: String, io: CoroutineDispatcher, ticks: () -> Long) = TimeSource {
    runInterruptible(io) {
        DatagramSocket().use { socket ->
            socket.soTimeout = 3000
            // A random transmit time ties the answer to this request.
            val nonce = Random.nextLong()
            val request = ByteBuffer.allocate(NTP_SIZE).put(0, 0x23).putLong(NTP_TRANSMIT, nonce)
            socket.connect(InetAddress.getByName(host), NTP_PORT)
            val sent = ticks()
            socket.send(DatagramPacket(request.array(), NTP_SIZE))
            val answer = ByteBuffer.allocate(NTP_SIZE)
            val packet = DatagramPacket(answer.array(), NTP_SIZE)
            socket.receive(packet)
            val received = ticks()

            val leap = answer.get(0).toInt() ushr 6 and 3
            val mode = answer.get(0).toInt() and 7
            val stratum = answer.get(1).toInt()
            if (packet.length < NTP_SIZE || mode != 4 || leap == 3 || stratum !in 1..15 || answer.getLong(24) != nonce) {
                throw IOException("$host: invalid answer")
            }
            val arrived = answer.ntpTime(32)
            val left = answer.ntpTime(NTP_TRANSMIT)
            val middle = arrived + Duration.between(arrived, left).dividedBy(2)
            middle.minusNanos(sent + (received - sent) / 2)
        }
    }
}

/** Reads the Date header of a website, for networks that block NTP. */
fun httpDate(url: String, http: OkHttpClient, io: CoroutineDispatcher, ticks: () -> Long) = TimeSource {
    runInterruptible(io) {
        val sent = ticks()
        val date = http.newCall(Request.Builder().url(url).head().build()).execute().use { it.header("Date") }
        val received = ticks()
        try {
            val time = ZonedDateTime.parse(date.orEmpty(), DateTimeFormatter.RFC_1123_DATE_TIME).toInstant()
            // The header has whole seconds, so on average half a second is missing.
            time.plusMillis(500).minusNanos(sent + (received - sent) / 2)
        } catch (e: DateTimeParseException) {
            throw IOException("$url: no valid Date header", e)
        }
    }
}
