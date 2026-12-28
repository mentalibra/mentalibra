package org.mentalibra.app

import android.content.Context
import android.content.Intent
import android.database.Cursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.system.ErrnoException
import android.system.OsConstants
import android.util.Log
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.io.SyncFailedException
import java.util.concurrent.CompletableFuture

/**
 * Reaches the folder of the backups for Rust, which decides what lies there
 * (see backup_folder_system.rs). Any app may offer that folder, for example
 * one of a cloud storage, so it holds documents and has no path.
 *
 * Files come and go as copies in the cache of this app. They are encrypted
 * already.
 */
object Backups {
  // The same numbers as in backup_folder_system.rs.
  private const val DONE = 0
  private const val FOLDER_GONE = 1
  private const val NO_SPACE = 2
  private const val REFUSED = 3

  /** No app knows our files, and Android adds no other ending to this kind. */
  private const val FILE_KIND = "application/octet-stream"

  /** A cloud storage first asks its server what is in the folder. */
  private const val LOADING_PAUSE_MILLIS = 500L
  private const val LOADING_ATTEMPTS = 40

  private const val BLOCK_BYTES = 65_536

  private const val ACCESS =
    Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION

  private class FolderGone(cause: Exception? = null) : IOException(cause)

  private var hasContext = false

  private var answer: CompletableFuture<Uri?>? = null

  // Called from Rust.

  /**
   * Shows the folders of all apps that offer some, and waits until somebody
   * has chosen one. Returns its address and its name, or null. Never call it
   * on the main thread.
   */
  @JvmStatic
  fun pickFolder(context: Context): Array<String>? {
    val answer = CompletableFuture<Uri?>()
    // Nobody can answer the question from before any more.
    replaceQuestion(answer)
    if (!MainActivity.askForFolder()) return null
    val folder = answer.get() ?: return null
    return try {
      // Otherwise the folder is lost with the next start of the phone.
      context.contentResolver.takePersistableUriPermission(folder, ACCESS)
      arrayOf(folder.toString(), readName(context, root(folder)))
    } catch (error: SecurityException) {
      Log.w("Mentalibra", "The folder may not be used for long", error)
      null
    } catch (error: IOException) {
      Log.w("Mentalibra", "The folder has gone at once", error)
      null
    }
  }

  /** The names of all files. Null if the folder is gone. */
  @JvmStatic
  fun listNames(context: Context, folder: String): Array<String>? = try {
    readChildren(context, Uri.parse(folder)).keys.toTypedArray()
  } catch (error: IOException) {
    Log.w("Mentalibra", "The folder of the backups cannot be read", error)
    null
  }

  /** Makes a new document out of the file at `path`. */
  @JvmStatic
  fun writeFile(context: Context, folder: String, name: String, path: String): Int =
    attempt { write(context, Uri.parse(folder), name, File(path)) }

  /** Copies a document to `path`, but no more than `limit` bytes of it. */
  @JvmStatic
  fun readFile(context: Context, folder: String, name: String, path: String, limit: Long): Int =
    attempt {
      val document = findDocument(context, Uri.parse(folder), name)
      val source = context.contentResolver.openInputStream(document)
        ?: throw FileNotFoundException(name)
      source.use { File(path).outputStream().use { target -> copy(source, target, limit) } }
    }

  @JvmStatic
  fun deleteFile(context: Context, folder: String, name: String): Int = attempt {
    delete(context, findDocument(context, Uri.parse(folder), name))
  }

  // Called from Android.

  /** Call before Rust makes a backup. */
  @Synchronized
  fun prepare(context: Context) {
    if (hasContext) return
    System.loadLibrary("mentalibra_app_lib")
    hasContext = installContext(context.applicationContext)
  }

  /** Null if somebody changed their mind. */
  @Synchronized
  fun answer(folder: Uri?) {
    answer?.complete(folder)
    answer = null
  }

  @Synchronized
  private fun replaceQuestion(next: CompletableFuture<Uri?>) {
    answer?.complete(null)
    answer = next
  }

  private fun write(context: Context, folder: Uri, name: String, file: File) {
    val resolver = context.contentResolver
    // Some apps would keep two documents with the same name.
    if (name in readChildren(context, folder)) throw IOException("$name is there already")
    val document = DocumentsContract.createDocument(resolver, root(folder), FILE_KIND, name)
      ?: throw IOException("the folder takes no files")
    try {
      if (readName(context, document) != name) throw IOException("the folder changes the name")
      val target = resolver.openFileDescriptor(document, "w") ?: throw FileNotFoundException(name)
      // Some apps only store the file once this is closed.
      ParcelFileDescriptor.AutoCloseOutputStream(target).use { opened ->
        file.inputStream().use { copy(it, opened, file.length()) }
        try {
          opened.fd.sync()
        } catch (_: SyncFailedException) {
          // Not every app hands out a real file.
        }
      }
    } catch (error: Exception) {
      // Half a file would only take up space, which may be what is missing.
      removeRest(context, document)
      throw error
    }
  }

  private fun removeRest(context: Context, document: Uri) {
    try {
      delete(context, document)
    } catch (error: Exception) {
      Log.w("Mentalibra", "A rest of a backup stays in the folder", error)
    }
  }

  private fun delete(context: Context, document: Uri) {
    if (!DocumentsContract.deleteDocument(context.contentResolver, document)) {
      throw IOException("the file cannot be deleted")
    }
  }

  private fun findDocument(context: Context, folder: Uri, name: String): Uri {
    val id = readChildren(context, folder)[name] ?: throw FileNotFoundException(name)
    return DocumentsContract.buildDocumentUriUsingTree(folder, id)
  }

  private fun root(folder: Uri): Uri = DocumentsContract
    .buildDocumentUriUsingTree(folder, DocumentsContract.getTreeDocumentId(folder))

  /** The identifier of every file by its name. */
  private fun readChildren(context: Context, folder: Uri): Map<String, String> {
    val children = DocumentsContract
      .buildChildDocumentsUriUsingTree(folder, DocumentsContract.getTreeDocumentId(folder))
    repeat(LOADING_ATTEMPTS) {
      query(context, children).use { files ->
        if (!files.extras.getBoolean(DocumentsContract.EXTRA_LOADING)) {
          return buildMap { while (files.moveToNext()) put(files.getString(1), files.getString(0)) }
        }
      }
      Thread.sleep(LOADING_PAUSE_MILLIS)
    }
    throw FolderGone()
  }

  private fun readName(context: Context, document: Uri): String {
    query(context, document).use { found ->
      if (!found.moveToFirst()) throw FolderGone()
      return found.getString(1).orEmpty()
    }
  }

  private fun query(context: Context, documents: Uri): Cursor {
    val columns = arrayOf(Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME)
    val found = try {
      context.contentResolver.query(documents, columns, null, null, null)
    } catch (error: RuntimeException) {
      // The app behind it is gone, or takes the permission back.
      throw FolderGone(error)
    }
    return found ?: throw FolderGone()
  }

  private fun copy(source: InputStream, target: OutputStream, limit: Long) {
    val block = ByteArray(BLOCK_BYTES)
    var rest = limit
    while (rest > 0) {
      val length = source.read(block, 0, minOf(rest, block.size.toLong()).toInt())
      if (length < 0) return
      target.write(block, 0, length)
      rest -= length
    }
  }

  /** Other apps answer here, so any error may come. */
  private fun attempt(work: () -> Unit): Int = try {
    work()
    DONE
  } catch (error: Exception) {
    Log.w("Mentalibra", "The folder of the backups does not work", error)
    when {
      error is FolderGone || error is SecurityException -> FOLDER_GONE
      isFull(error) -> NO_SPACE
      else -> REFUSED
    }
  }

  private fun isFull(error: Exception): Boolean =
    generateSequence<Throwable>(error) { it.cause }
      .any { it is ErrnoException && it.errno in listOf(OsConstants.ENOSPC, OsConstants.EDQUOT) }

  /** Returns whether it worked. */
  private external fun installContext(context: Context): Boolean
}
