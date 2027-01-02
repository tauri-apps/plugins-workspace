// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

package app.tauri.dialog

import android.app.Activity
import android.app.Dialog
import android.content.Intent
import android.os.Handler
import android.os.Looper
import android.webkit.MimeTypeMap
import androidx.activity.result.ActivityResult
import androidx.appcompat.app.AppCompatActivity
import app.tauri.Logger
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.google.android.material.dialog.MaterialAlertDialogBuilder

@InvokeArg
class Filter {
  lateinit var extensions: Array<String>
}

@InvokeArg
class FilePickerOptions {
  lateinit var filters: Array<Filter>
  var multiple: Boolean? = null
  var pickerMode: String? = null
}

@InvokeArg
class MessageOptions {
  var title: String? = null
  lateinit var message: String
  var okButtonLabel: String? = null
  var noButtonLabel: String? = null
  var cancelButtonLabel: String? = null
}

@InvokeArg
class SaveFileDialogOptions {
  var fileName: String? = null
  lateinit var filters: Array<Filter>
}

@TauriPlugin
class DialogPlugin(private val activity: Activity): Plugin(activity) {
  var filePickerOptions: FilePickerOptions? = null
  // Accessed only on the UI thread; activity results do not cover message dialogs.
  private val pendingMessages = HashMap<Activity, MutableMap<Invoke, Dialog>>()

  @Command
  fun showFilePicker(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(FilePickerOptions::class.java)
      val parsedTypes = parseFiltersOption(args.filters)

      // TODO: ACTION_OPEN_DOCUMENT ??
      val intent = Intent(Intent.ACTION_GET_CONTENT)
      intent.addCategory(Intent.CATEGORY_OPENABLE)

      if (args.pickerMode == "image") {
        intent.type = "image/*"
      } else if (args.pickerMode == "video") {
        intent.type = "video/*"
      } else if (args.pickerMode == "media") {
        intent.type = "*/*"
        intent.putExtra(Intent.EXTRA_MIME_TYPES, arrayOf("video/*", "image/*"))
      } else if (parsedTypes.isNotEmpty()) {
        intent.type = "*/*"
        intent.putExtra(Intent.EXTRA_MIME_TYPES, parsedTypes)
      } else {
        intent.type = "*/*"
      }

      intent.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, args.multiple ?: false)

      startActivityForResult(invoke, intent, "filePickerResult")
    } catch (ex: Exception) {
      val message = ex.message ?: "Failed to pick file"
      Logger.error(message)
      invoke.reject(message)
    }
  }

  @ActivityCallback
  fun filePickerResult(invoke: Invoke, result: ActivityResult) {
    try {
      val files = when (result.resultCode) {
        Activity.RESULT_OK -> pickedFiles(result.data)
        Activity.RESULT_CANCELED -> null
        else -> return invoke.reject("Failed to pick files")
      }
      invoke.resolveObject(mapOf("files" to files))
    } catch (ex: java.lang.Exception) {
      val message = ex.message ?: "Failed to read file pick result"
      Logger.error(message)
      invoke.reject(message)
    }
  }

  private fun pickedFiles(data: Intent?): List<String>? {
    val clipData = data?.clipData ?: return data?.data?.let { listOf(it.toString()) }
    return List(clipData.itemCount) { index ->
      val uri = requireNotNull(clipData.getItemAt(index).uri) { "Missing URI for selected file" }
      uri.toString()
    }
  }

  private fun parseFiltersOption(filters: Array<Filter>): Array<String> {
    val mimeTypes = mutableListOf<String>()
    for (filter in filters) {
      for (ext in filter.extensions) {
        if (ext.contains('/')) {
          mimeTypes.add(if (ext == "text/csv") "text/comma-separated-values" else ext)
        } else {
          MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext)?.let {
            mimeTypes.add(it)
          }
        }
      }
    }
    return mimeTypes.toTypedArray()
  }

  // Removes the pending call and reports whether it was still open.
  private fun untrackMessage(invoke: Invoke, origin: Activity): Boolean {
    if (!invoke.isContextual) {
      return true
    }
    val pending = pendingMessages[origin]
    val open = pending?.remove(invoke) != null
    if (pending != null && pending.isEmpty()) {
      pendingMessages.remove(origin)
    }
    return open
  }

  override fun onDestroy(activity: AppCompatActivity) {
    val pending = pendingMessages.remove(activity) ?: return
    for ((invoke, dialog) in pending) {
      dialog.dismiss()
      invoke.reject(ORIGIN_UNAVAILABLE_MESSAGE, ORIGIN_UNAVAILABLE)
    }
  }

  @Command
  fun showMessageDialog(invoke: Invoke) {
    val args = invoke.parseArgs(MessageOptions::class.java)

    if (!invoke.isContextual && activity.isFinishing) {
      invoke.reject("App is finishing")
      return
    }

    Handler(Looper.getMainLooper())
      .post {
        val presenter = presentingActivity(invoke) ?: run {
          invoke.reject(ORIGIN_UNAVAILABLE_MESSAGE, ORIGIN_UNAVAILABLE)
          return@post
        }
        val handler = { value: String ->
          if (untrackMessage(invoke, presenter)) {
            val ret = JSObject()
            ret.put("value", value)
            invoke.resolve(ret)
          }
        }

        val builder = MaterialAlertDialogBuilder(presenter)

        if (args.title != null) {
          builder.setTitle(args.title)
        }

        val okButtonLabel = args.okButtonLabel ?: "Ok"

        builder
          .setMessage(args.message)
          .setPositiveButton(okButtonLabel) { dialog, _ ->
            dialog.dismiss()
            handler(okButtonLabel)
          }
          .setOnCancelListener { dialog ->
            dialog.dismiss()
            handler(args.cancelButtonLabel ?: "Cancel")
          }

        if (args.noButtonLabel != null) {
          builder.setNeutralButton(args.noButtonLabel) { dialog, _ ->
            dialog.dismiss()
            handler(args.noButtonLabel!!)
          }
        }

        if (args.cancelButtonLabel != null) {
          builder.setNegativeButton( args.cancelButtonLabel) { dialog, _ ->
            dialog.dismiss()
            handler(args.cancelButtonLabel!!)
          }
        }

        val dialog = builder.show()
        if (invoke.isContextual) {
          pendingMessages.getOrPut(presenter) { mutableMapOf() }[invoke] = dialog
        }
      }
  }

  @Command
  fun saveFileDialog(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(SaveFileDialogOptions::class.java)
      val parsedTypes = parseFiltersOption(args.filters)

      val intent = Intent(Intent.ACTION_CREATE_DOCUMENT)
      intent.addCategory(Intent.CATEGORY_OPENABLE)
      intent.putExtra(Intent.EXTRA_TITLE, args.fileName ?: "")
      if (parsedTypes.size == 1) {
        intent.type = parsedTypes.first()
      } else {
        intent.type = "*/*"
        intent.putExtra(Intent.EXTRA_MIME_TYPES, parsedTypes)
      }

      startActivityForResult(invoke, intent, "saveFileDialogResult")
    } catch (ex: Exception) {
      val message = ex.message ?: "Failed to pick save file"
      Logger.error(message)
      invoke.reject(message)
    }
  }

  @ActivityCallback
  fun saveFileDialogResult(invoke: Invoke, result: ActivityResult) {
    try {
      val file = when (result.resultCode) {
        Activity.RESULT_OK -> result.data?.data?.toString()
        Activity.RESULT_CANCELED -> null
        else -> return invoke.reject("Failed to pick save file")
      }
      invoke.resolveObject(mapOf("file" to file))
    } catch (ex: java.lang.Exception) {
      val message = ex.message ?: "Failed to read file pick result"
      Logger.error(message)
      invoke.reject(message)
    }
  }
}

private const val ORIGIN_UNAVAILABLE = "ORIGIN_UNAVAILABLE"
private const val ORIGIN_UNAVAILABLE_MESSAGE = "the activity that originated the call is no longer available"
