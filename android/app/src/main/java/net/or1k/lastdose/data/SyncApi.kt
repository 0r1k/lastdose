package net.or1k.lastdose.data

import java.io.IOException
import java.time.Duration
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.runInterruptible
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody

/** Connects a device to a server. Written as `address#token`. */
data class SyncCode(val url: HttpUrl, val token: String) {
    val text get() = "$url#$token"

    override fun toString() = "SyncCode($url)" // keeps the token out of logs

    companion object {
        fun parse(s: String): SyncCode? {
            val address = s.trim().substringBefore('#')
            val token = s.trim().substringAfter('#', "")
            val url = address.trimEnd('/').toHttpUrlOrNull() ?: return null
            // The token gives full access, so it must not travel unencrypted.
            // 10.0.2.2 is the computer that runs the emulator.
            if (!url.isHttps && url.host != "10.0.2.2") return null
            if (token.isEmpty() || token.any { it !in '!'..'~' }) return null
            return SyncCode(url, token)
        }
    }
}

enum class SyncError { Unreachable, Rejected, Unexpected }

class SyncException(val error: SyncError, cause: Throwable? = null) : IOException(error.name, cause)

private val json = Json { ignoreUnknownKeys = true }

/** Talks to a LastDose sync server. */
class SyncApi(client: OkHttpClient, private val io: CoroutineDispatcher) {
    private val http = client.newBuilder().callTimeout(Duration.ofSeconds(15)).followRedirects(false).build()

    /** Asks for changes made since [revision] of the server [serverId]. */
    suspend fun poll(code: SyncCode, serverId: String, revision: Long): Reply {
        val url = code.url.newBuilder().addPathSegments("v1/state")
            .addQueryParameter("server", serverId)
            .addQueryParameter("since", revision.toString())
            .build()
        return send(code, Request.Builder().url(url))
    }

    /** Sends the local history; the reply has the merged one. */
    suspend fun sync(code: SyncCode, history: History): Reply {
        val url = code.url.newBuilder().addPathSegments("v1/sync").build()
        val body = json.encodeToString(history).toRequestBody("application/json".toMediaType())
        return send(code, Request.Builder().url(url).post(body))
    }

    private suspend fun send(code: SyncCode, request: Request.Builder): Reply = runInterruptible(io) {
        val call = http.newCall(request.header("Authorization", "Bearer ${code.token}").build())
        try {
            call.execute().use { response ->
                when (response.code) {
                    200 -> json.decodeFromString<Reply>(response.body.string())
                    401 -> throw SyncException(SyncError.Rejected)
                    else -> throw SyncException(SyncError.Unexpected)
                }
            }
        } catch (e: SyncException) {
            throw e
        } catch (e: IOException) {
            throw SyncException(SyncError.Unreachable, e)
        } catch (e: SerializationException) {
            throw SyncException(SyncError.Unexpected, e)
        }
    }
}
