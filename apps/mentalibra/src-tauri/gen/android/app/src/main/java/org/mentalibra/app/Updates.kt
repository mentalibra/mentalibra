package org.mentalibra.app

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.content.pm.PackageInstaller.SessionParams
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.util.Log
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.ProcessLifecycleOwner
import java.io.File
import java.io.IOException
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ExecutionException
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException

/**
 * Installs new versions of this app for Rust, which decides when and has
 * checked the package (see update_system.rs and background_updates.rs).
 * Needs neither a household nor the key store.
 */
object Updates {
  // The same numbers as in update_system.rs.
  private const val UNMETERED = 0
  private const val METERED = 1
  private const val OFFLINE = 2

  private const val SILENT = 0
  private const val WITH_QUESTION = 1
  private const val ACCESS_MISSING = 2

  private const val INSTALLING = 0
  private const val NOT_ALLOWED = 1
  private const val NEEDS_ANSWER = 2
  private const val FAILED = 3
  private const val ASKING = 4

  /** Android reads the whole package before it answers. */
  private const val LONGEST_ANSWER_MINUTES = 2L

  /** Somebody has to read a question. */
  private const val LONGEST_QUESTION_MINUTES = 5L

  private var hasContext = false

  /** The installation that waits for Android. A later answer finds nothing. */
  private class Attempt(val mayAsk: Boolean) {
    val outcome = CompletableFuture<Int>()

    /** The question of Android is open. */
    @Volatile
    var isAsked = false
  }

  private val attempts = ConcurrentHashMap<Int, Attempt>()

  // Called from Rust.

  @JvmStatic
  fun readConnection(context: Context): Int {
    val manager = context.getSystemService(ConnectivityManager::class.java)
    val network = manager.getNetworkCapabilities(manager.activeNetwork)
    return when {
      network == null -> OFFLINE
      network.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED) -> UNMETERED
      else -> METERED
    }
  }

  /** From Android 12 on, an app may update itself without a question. */
  @JvmStatic
  fun readAccess(context: Context): Int = when {
    !context.packageManager.canRequestPackageInstalls() -> ACCESS_MISSING
    Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> SILENT
    else -> WITH_QUESTION
  }

  /**
   * Waits until Android takes over, asks or refuses. If it works, Android ends
   * this process. Never call it on the main thread.
   */
  @JvmStatic
  fun install(context: Context, path: String, mayAsk: Boolean): Int {
    if (readAccess(context) == ACCESS_MISSING) {
      if (mayAsk) openInstallSettings(context)
      return NOT_ALLOWED
    }
    val installer = context.packageManager.packageInstaller
    var session = -1
    return try {
      installer.mySessions.forEach { abandon(installer, it.sessionId) }
      val file = File(path)
      session = installer.createSession(describe(context, file))
      val attempt = Attempt(mayAsk)
      attempts[session] = attempt
      val isCommitted = installer.openSession(session).use { opened ->
        opened.openWrite("update.apk", 0, file.length()).use { target ->
          file.inputStream().use { it.copyTo(target) }
          opened.fsync(target)
        }
        // Somebody may have opened the app meanwhile. It must not vanish.
        val isFree = mayAsk || !isAppOpen()
        if (isFree) opened.commit(resultIntent(context, session).intentSender)
        isFree
      }
      if (isCommitted) {
        finish(installer, session, await(attempt))
      } else {
        finish(installer, session, NEEDS_ANSWER)
      }
    } catch (error: IOException) {
      refuse(installer, session, error)
    } catch (error: SecurityException) {
      // The permission was taken away just now.
      refuse(installer, session, error)
      if (readAccess(context) == ACCESS_MISSING) NOT_ALLOWED else FAILED
    } catch (error: IllegalStateException) {
      refuse(installer, session, error)
    } catch (error: IllegalArgumentException) {
      refuse(installer, session, error)
    } catch (error: ExecutionException) {
      refuse(installer, session, error)
    } catch (error: TimeoutException) {
      refuse(installer, session, error)
    } finally {
      attempts.remove(session)
    }
  }

  // Called from Android.

  /** Looks for an update. Installs it only while nobody uses the app. */
  fun run(context: Context) {
    // The notifications belong to the reminders.
    Reminders.prepare(context)
    prepare(context)
    val folder = context.dataDir.absolutePath
    lookForUpdate(folder)
    if (!isAppOpen()) finishUpdate(folder)
  }

  /** Call before Rust reads the network or installs anything. */
  @Synchronized
  fun prepare(context: Context) {
    if (hasContext) return
    System.loadLibrary("mentalibra_app_lib")
    hasContext = installContext(context.applicationContext)
  }

  fun isAppOpen(): Boolean =
    ProcessLifecycleOwner.get().lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)

  /** What Android says about an installation. */
  fun answer(context: Context, session: Int, status: Int, question: Intent?) {
    val attempt = attempts[session]
    if (status != PackageInstaller.STATUS_PENDING_USER_ACTION) {
      val isDone = status == PackageInstaller.STATUS_SUCCESS
      if (!isDone) Log.w("Mentalibra", "Android does not install the update: $status")
      // Whoever says no has not run into a problem.
      val isDeclined = status == PackageInstaller.STATUS_FAILURE_ABORTED && attempt?.isAsked == true
      attempt?.outcome?.complete(
        when {
          isDone -> INSTALLING
          isDeclined -> ASKING
          else -> FAILED
        }
      )
      return
    }
    // Without us nobody waits for the answer any more.
    if (attempt == null) {
      abandon(context.packageManager.packageInstaller, session)
      return
    }
    attempt.isAsked =
      attempt.mayAsk && question != null && MainActivity.open(withoutGrants(question))
    if (!attempt.isAsked) attempt.outcome.complete(NEEDS_ANSWER)
  }

  /** An open question gets more time. It stays open even after that. */
  private fun await(attempt: Attempt): Int = try {
    attempt.outcome.get(LONGEST_ANSWER_MINUTES, TimeUnit.MINUTES)
  } catch (error: TimeoutException) {
    if (!attempt.isAsked) throw error
    try {
      attempt.outcome.get(LONGEST_QUESTION_MINUTES, TimeUnit.MINUTES)
    } catch (_: TimeoutException) {
      ASKING
    }
  }

  /** Whatever comes with it, it opens a page and gives nothing away. */
  private fun withoutGrants(question: Intent): Intent =
    Intent(question).apply { flags = Intent.FLAG_ACTIVITY_NEW_TASK }

  private fun describe(context: Context, file: File): SessionParams {
    val parameters = SessionParams(SessionParams.MODE_FULL_INSTALL)
    // Android refuses any other app.
    parameters.setAppPackageName(context.packageName)
    parameters.setSize(file.length())
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
      parameters.setRequireUserAction(SessionParams.USER_ACTION_NOT_REQUIRED)
    }
    return parameters
  }

  /** Android fills in the result, so this one has to be mutable. */
  private fun resultIntent(context: Context, session: Int): PendingIntent {
    val mutable = when {
      Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> PendingIntent.FLAG_MUTABLE
      else -> 0
    }
    return PendingIntent.getBroadcast(
      context,
      session,
      Intent(context, InstallResultReceiver::class.java),
      mutable or PendingIntent.FLAG_UPDATE_CURRENT,
    )
  }

  private fun openInstallSettings(context: Context) {
    val settings = Intent(
      Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
      Uri.fromParts("package", context.packageName, null),
    )
    Handler(Looper.getMainLooper()).post { MainActivity.open(settings) }
  }

  /** A session that nobody will answer takes up space. */
  private fun finish(installer: PackageInstaller, session: Int, outcome: Int): Int {
    if (outcome == NEEDS_ANSWER) abandon(installer, session)
    return outcome
  }

  private fun refuse(installer: PackageInstaller, session: Int, error: Exception): Int {
    Log.w("Mentalibra", "The update was not installed", error)
    abandon(installer, session)
    return FAILED
  }

  private fun abandon(installer: PackageInstaller, session: Int) {
    try {
      installer.abandonSession(session)
    } catch (_: SecurityException) {
      // It is gone already.
    } catch (_: IllegalStateException) {
      // Likewise.
    }
  }

  /** Returns whether it worked. */
  private external fun installContext(context: Context): Boolean
  private external fun lookForUpdate(dataFolder: String)
  private external fun finishUpdate(dataFolder: String)
}
