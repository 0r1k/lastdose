package net.or1k.lastdose

import java.time.Duration
import java.time.Instant
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import net.or1k.lastdose.data.Ack
import net.or1k.lastdose.data.Anchor
import net.or1k.lastdose.data.Badge
import net.or1k.lastdose.data.Event
import net.or1k.lastdose.data.EventKind
import net.or1k.lastdose.data.Habit
import net.or1k.lastdose.data.History
import net.or1k.lastdose.data.LogLine
import net.or1k.lastdose.data.Run
import net.or1k.lastdose.data.SyncCode
import net.or1k.lastdose.data.TimeSource
import net.or1k.lastdose.data.TrustedClock
import net.or1k.lastdose.data.instantOfNanos
import net.or1k.lastdose.data.log
import net.or1k.lastdose.data.toNanos
import net.or1k.lastdose.ui.MEDAL
import net.or1k.lastdose.ui.compact
import net.or1k.lastdose.ui.digits
import net.or1k.lastdose.ui.medalColor
import net.or1k.lastdose.ui.owl
import net.or1k.lastdose.ui.owlColor
import net.or1k.lastdose.ui.partyOwl
import net.or1k.lastdose.ui.pendingBadge
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class HistoryTest {
    private fun at(hour: Long) = Instant.ofEpochSecond(1_800_000_000 + hour * 3600)
    private fun ev(hour: Long, kind: EventKind) = Event(at(hour), "smoking", kind)
    private val start = EventKind.Start
    private val reset = EventKind.Reset

    @Test
    fun runsFromEventsInAnyOrder() {
        // Relapse and restart can share one moment.
        val h = History(
            listOf(ev(9, start), ev(5, start), ev(5, reset), ev(5, EventKind.Relapse), ev(0, start), ev(3, start)),
            listOf(Ack("smoking", at(5), 1), Ack("smoking", at(0), 4)),
        )
        assertEquals(listOf(Run(at(0), at(5)), Run(at(5), null)), h.runs(Habit.Smoking))
        assertEquals(1, h.counter(Habit.Smoking)?.seenBadges)
        assertNull(h.counter(Habit.Alcohol))
    }

    @Test
    fun mergeIsAUnionInAnyOrder() {
        val a = History(listOf(ev(0, start), ev(5, reset)), listOf(Ack("smoking", at(0), 1)))
        val b = History(listOf(ev(7, start), ev(0, start)), listOf(Ack("smoking", at(0), 3)))
        assertEquals(a.merge(b), b.merge(a))
        assertEquals(a.merge(b), a.merge(b).merge(a))
        assertEquals(3, a.merge(b).events.size)
        assertEquals(listOf(3), a.merge(b).acks.map { it.badges })
    }

    @Test
    fun wireFormatIsTheOneOfTheServer() {
        val text = """{"events":[{"time":"2026-12-25T02:15:43.500000001Z","habit":"bad_food","kind":"reset",""" +
            """"lasted_ns":5}],"acks":[]}"""
        val h = Json.decodeFromString<History>(text)
        assertEquals(text, Json.encodeToString(h))
        // Another device may write the same moment with fewer digits.
        val short = Json.decodeFromString<Event>("""{"time":"2026-12-25T02:15:43.5Z","habit":"x","kind":"start"}""")
        assertEquals(Instant.parse("2026-12-25T02:15:43.500Z"), short.time)
        assertEquals(h.events[0].time, instantOfNanos(h.events[0].time.toNanos()))
    }

    @Test
    fun newEventsKeepTheirOrder() {
        val h = History(listOf(ev(5, start)))
        assertEquals(at(5).plusNanos(1), h.eventTime(Habit.Smoking, at(4)))
        assertEquals(at(6), h.eventTime(Habit.Smoking, at(6)))
    }

    @Test
    fun badgesAndLog() {
        val h = Duration::ofHours
        assertEquals(listOf(0, 0, 1, 3, 12), listOf(0L, 23, 24, 96, 100_000).map { Badge.earned(h(it)) })
        assertEquals(0.5f, Badge.progress(h(36)))
        assertEquals(2048L, Badge.LastDose.threshold.toDays())

        val history = History(listOf(ev(0, start), ev(50, EventKind.Relapse), ev(50, reset), ev(50, start)))
        val log = history.log(Habit.Smoking, at(75)).map {
            when (it) {
                is LogLine.Earned -> it.badge.name
                is LogLine.Happened -> it.event.kind.name
            }
        }
        assertEquals(listOf("DayOne", "Start", "Reset", "Relapse", "SecondWind", "DayOne", "Start"), log)
        assertEquals(Badge.DayOne, pendingBadge(history, at(75))?.badge)
        assertNull(pendingBadge(history, at(73)))
        assertEquals("2d 01:00:05", compact(h(49).plusSeconds(5)))
    }

    @Test
    fun syncCodes() {
        val code = SyncCode.parse(" https://example.org/api/#abc\n")!!
        assertEquals("https://example.org/api#abc", code.text)
        assertEquals("https://example.org/api/v1/sync", code.url.newBuilder().addPathSegments("v1/sync").build().toString())
        assertTrue("abc" !in code.toString())
        for (bad in listOf("", "https://example.org", "https://example.org#", "http://example.org#abc", "x#abc")) {
            assertNull(bad, SyncCode.parse(bad))
        }
    }

    @Test
    fun clockTakesTheMedianAndSurvivesSleep() = runTest {
        var ticks = 1_000_000_000L
        fun says(hour: Long) = TimeSource { at(hour) }
        val down = TimeSource { throw java.io.IOException() }
        val clock = TrustedClock(listOf(says(1), says(99), says(1)), listOf(says(50)), { ticks }, boot = 7)
        assertNull(clock.now())
        assertTrue(clock.sync())
        ticks += Duration.ofHours(8).toNanos()
        assertEquals(at(9).plusSeconds(1), clock.now())

        val offline = TrustedClock(listOf(down), listOf(down), { ticks }, boot = 7)
        assertTrue(!offline.sync())
        offline.restore(clock.anchor.value!!.copy(boot = 6))
        assertNull("another boot", offline.now())
        offline.restore(clock.anchor.value!!)
        assertEquals(clock.now(), offline.now())
        assertNotNull(Anchor(at(0), 0, 7))

        val fallback = TrustedClock(listOf(down), listOf(says(50)), { ticks }, boot = 7)
        assertTrue(fallback.sync())
    }

    @Test
    fun spritesAreCompleteAndStable() {
        for (frame in 0 until 100) for (s in listOf(owl(frame), partyOwl(frame))) {
            assertEquals(22, s.size)
            assertTrue(s.all { row -> row.length == 20 && row.all { it == '.' || owlColor(it) != null } })
        }
        val black = androidx.compose.ui.graphics.Color.Black
        assertTrue(MEDAL.all { row -> row.length == 16 && row.all { it == '.' || medalColor(it, black) != null } })
        assertEquals(setOf(23 + 2 * 2), digits("12|34|56").map { it.length }.toSet())
    }
}
