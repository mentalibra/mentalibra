package org.mentalibra.push

import android.content.Context

/** What the push service learned, kept in SharedPreferences so the app can read it later. */
object PushState {
    private const val PREFS = "mentalibra-unifiedpush"
    private const val ENDPOINT = "endpoint"
    private const val ERROR = "error"
    private const val WAKES = "wakes"
    private const val MAX_WAKES = 20

    private fun prefs(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    fun endpoint(context: Context): String? = prefs(context).getString(ENDPOINT, null)

    fun error(context: Context): String? = prefs(context).getString(ERROR, null)

    /** Times (ms since epoch) and payload sizes of the last wake signals, newest first. */
    fun wakes(context: Context): List<Pair<Long, Int>> =
        prefs(context).getString(WAKES, "")!!
            .split(';')
            .filter { it.isNotBlank() }
            .mapNotNull { entry ->
                val parts = entry.split(':')
                val time = parts.getOrNull(0)?.toLongOrNull() ?: return@mapNotNull null
                time to (parts.getOrNull(1)?.toIntOrNull() ?: 0)
            }

    fun setEndpoint(context: Context, url: String?) {
        prefs(context).edit().putString(ENDPOINT, url).remove(ERROR).apply()
    }

    fun setError(context: Context, message: String) {
        prefs(context).edit().putString(ERROR, message).apply()
    }

    fun addWake(context: Context, time: Long, size: Int) {
        val entries = listOf(time to size) + wakes(context)
        val value = entries.take(MAX_WAKES).joinToString(";") { "${it.first}:${it.second}" }
        prefs(context).edit().putString(WAKES, value).apply()
    }
}
