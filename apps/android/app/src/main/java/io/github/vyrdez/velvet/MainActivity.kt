package io.github.vyrdez.velvet

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.text.Editable
import android.text.InputType
import android.text.TextWatcher
import android.util.Log
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputConnectionWrapper
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.Toast
import androidx.activity.OnBackPressedCallback
import androidx.core.content.FileProvider
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.google.androidgamesdk.GameActivity
import java.io.File

class MainActivity : GameActivity() {

    companion object {
        private const val TAG = "Velvet"

        init {
            try {
                System.loadLibrary("mpv")
            } catch (e: UnsatisfiedLinkError) {
                Log.w(TAG, "libmpv preload skipped: ${e.message}")
            }
            System.loadLibrary("velvet")
        }
    }

    private external fun nativeOnBackPressed(): Boolean
    private external fun nativeOnTextInput(text: String): Boolean
    private external fun nativeOnKeyCode(keyCode: Int): Boolean
    private external fun nativeOnSafeInsets(topDp: Float, bottomDp: Float, leftDp: Float, rightDp: Float)

    private var imeEditText: VelvetImeEditText? = null
    private var imeVisibleRequested: Boolean = false

    /**
     * Real native EditText proxy (alpha = 0.01f, 4x4px, non-clickable) so Gboard,
     * Samsung Keyboard, SwiftKey, and Android 11–15 InputMethodManager treat Velvet as
     * a first-class text editor and deliver all commits, composing edits, and deletes.
     */
    private inner class VelvetImeEditText(context: Context) : EditText(context) {
        private val sentinel = " "
        private var lastSynced: String = sentinel
        private var internalUpdate: Boolean = false

        init {
            isFocusable = false
            isFocusableInTouchMode = false
            isClickable = false
            isLongClickable = false
            isCursorVisible = false
            visibility = View.GONE
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO
            }
            background = null
            alpha = 0.01f
            setPadding(0, 0, 0, 0)
            setTextColor(0x00000000)
            setHighlightColor(0x00000000)
            inputType = InputType.TYPE_CLASS_TEXT or
                InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS or
                InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD
            imeOptions = EditorInfo.IME_ACTION_SEARCH or
                EditorInfo.IME_FLAG_NO_EXTRACT_UI or
                EditorInfo.IME_FLAG_NO_FULLSCREEN
            isSingleLine = true
            resetBuffer()

            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
                override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
                override fun afterTextChanged(s: Editable?) {
                    if (internalUpdate) return
                    val current = s?.toString() ?: ""
                    if (current.isEmpty()) {
                        // User pressed backspace on sentinel
                        nativeOnKeyCode(KeyEvent.KEYCODE_DEL)
                        resetBuffer()
                        return
                    }
                    // Compute common prefix between lastSynced and current
                    var common = 0
                    val minLen = minOf(lastSynced.length, current.length)
                    while (common < minLen && lastSynced[common] == current[common]) {
                        common++
                    }
                    val deleted = lastSynced.length - common
                    repeat(deleted) {
                        nativeOnKeyCode(KeyEvent.KEYCODE_DEL)
                    }
                    if (current.length > common) {
                        val inserted = current.substring(common)
                        if (inserted.isNotEmpty()) {
                            nativeOnTextInput(inserted)
                        }
                    }
                    lastSynced = current
                    // Keep buffer bounded so long sessions never accumulate huge strings
                    if (current.length > 64) {
                        resetBuffer()
                    }
                }
            })

            setOnEditorActionListener { _, _, _ ->
                nativeOnKeyCode(KeyEvent.KEYCODE_ENTER)
                setSoftKeyboardVisible(false)
                true
            }
        }

        fun resetBuffer() {
            internalUpdate = true
            setText(sentinel)
            setSelection(sentinel.length)
            lastSynced = sentinel
            internalUpdate = false
        }

        override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection? {
            val base = super.onCreateInputConnection(outAttrs) ?: return null
            outAttrs.imeOptions = outAttrs.imeOptions or
                EditorInfo.IME_ACTION_SEARCH or
                EditorInfo.IME_FLAG_NO_EXTRACT_UI or
                EditorInfo.IME_FLAG_NO_FULLSCREEN
            return object : InputConnectionWrapper(base, true) {
                override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean {
                    val cur = text?.toString() ?: ""
                    if (beforeLength > 0 && cur.length <= sentinel.length) {
                        repeat(beforeLength) {
                            nativeOnKeyCode(KeyEvent.KEYCODE_DEL)
                        }
                        return true
                    }
                    return super.deleteSurroundingText(beforeLength, afterLength)
                }

                override fun sendKeyEvent(event: KeyEvent): Boolean {
                    if (event.action == KeyEvent.ACTION_DOWN) {
                        when (event.keyCode) {
                            KeyEvent.KEYCODE_DEL -> {
                                val cur = text?.toString() ?: ""
                                if (cur.length <= sentinel.length) {
                                    nativeOnKeyCode(KeyEvent.KEYCODE_DEL)
                                    return true
                                }
                            }
                            KeyEvent.KEYCODE_ENTER,
                            KeyEvent.KEYCODE_NUMPAD_ENTER -> {
                                nativeOnKeyCode(KeyEvent.KEYCODE_ENTER)
                                setSoftKeyboardVisible(false)
                                return true
                            }
                            KeyEvent.KEYCODE_ESCAPE -> {
                                nativeOnKeyCode(KeyEvent.KEYCODE_ESCAPE)
                                setSoftKeyboardVisible(false)
                                return true
                            }
                        }
                    }
                    return super.sendKeyEvent(event)
                }
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        applyImmersiveMode()

        // Attach real native EditText IME bridge so Gboard / soft keyboards commit text reliably
        val edit = VelvetImeEditText(this)
        imeEditText = edit
        val contentRoot = findViewById<ViewGroup>(android.R.id.content)
        contentRoot?.addView(
            edit,
            FrameLayout.LayoutParams(4, 4, Gravity.TOP or Gravity.START)
        )

        // Forward physical notch / cutout + system bar safe insets (in logical dp) to Rust
        ViewCompat.setOnApplyWindowInsetsListener(window.decorView) { _, insets ->
            val density = resources.displayMetrics.density.coerceAtLeast(1f)
            val safe = insets.getInsetsIgnoringVisibility(
                WindowInsetsCompat.Type.statusBars() or WindowInsetsCompat.Type.displayCutout()
            )
            val nav = insets.getInsetsIgnoringVisibility(WindowInsetsCompat.Type.navigationBars())
            nativeOnSafeInsets(
                safe.top / density,
                nav.bottom / density,
                safe.left / density,
                safe.right / density
            )
            insets
        }
        ViewCompat.requestApplyInsets(window.decorView)

        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                if (!nativeOnBackPressed()) {
                    moveTaskToBack(true)
                }
            }
        })
    }

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (event.keyCode == KeyEvent.KEYCODE_BACK) {
            if (event.action == KeyEvent.ACTION_DOWN) {
                return true
            }
            if (event.action == KeyEvent.ACTION_UP) {
                onBackPressedDispatcher.onBackPressed()
                return true
            }
        }
        if (event.action == KeyEvent.ACTION_MULTIPLE) {
            val chars = event.characters
            if (!chars.isNullOrEmpty() && nativeOnTextInput(chars)) {
                return true
            }
        } else if (event.action == KeyEvent.ACTION_DOWN) {
            val keyCode = event.keyCode
            when (keyCode) {
                KeyEvent.KEYCODE_DEL,
                KeyEvent.KEYCODE_FORWARD_DEL,
                KeyEvent.KEYCODE_ENTER,
                KeyEvent.KEYCODE_NUMPAD_ENTER,
                KeyEvent.KEYCODE_ESCAPE,
                KeyEvent.KEYCODE_DPAD_LEFT,
                KeyEvent.KEYCODE_DPAD_RIGHT,
                KeyEvent.KEYCODE_DPAD_UP,
                KeyEvent.KEYCODE_DPAD_DOWN -> {
                    if (nativeOnKeyCode(keyCode)) {
                        return true
                    }
                }
            }
            if (!event.isCtrlPressed && !event.isAltPressed && !event.isMetaPressed) {
                val ch = event.unicodeChar
                if (ch >= 32) {
                    val text = String(Character.toChars(ch))
                    if (nativeOnTextInput(text)) {
                        return true
                    }
                }
            }
        }
        return super.dispatchKeyEvent(event)
    }

    /**
     * Invoked from Rust (via JNI) when an egui text input gains or loses focus.
     */
    @Suppress("unused")
    fun setSoftKeyboardVisible(visible: Boolean) {
        imeVisibleRequested = visible
        runOnUiThread {
            try {
                val imm = getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
                    ?: return@runOnUiThread
                val edit = imeEditText
                if (visible) {
                    if (edit != null) {
                        edit.visibility = View.VISIBLE
                        edit.isFocusable = true
                        edit.isFocusableInTouchMode = true
                        edit.resetBuffer()
                        edit.requestFocus()
                        edit.post {
                            if (imeVisibleRequested) {
                                edit.requestFocus()
                                imm.restartInput(edit)
                                imm.showSoftInput(edit, InputMethodManager.SHOW_IMPLICIT)
                            }
                        }
                        edit.postDelayed({
                            if (imeVisibleRequested && !edit.hasFocus()) {
                                edit.requestFocus()
                                imm.showSoftInput(edit, InputMethodManager.SHOW_IMPLICIT)
                            }
                        }, 80)
                    } else {
                        imm.showSoftInput(window.decorView, InputMethodManager.SHOW_IMPLICIT)
                    }
                } else {
                    val token = edit?.windowToken ?: window.decorView.windowToken
                    imm.hideSoftInputFromWindow(token, 0)
                    edit?.clearFocus()
                    edit?.isFocusable = false
                    edit?.isFocusableInTouchMode = false
                    edit?.visibility = View.GONE
                }
            } catch (e: Exception) {
                Log.w(TAG, "setSoftKeyboardVisible($visible) failed: ${e.message}")
            }
        }
    }

    /**
     * Invoked from Rust (via JNI) when the user swipes vertically on the left side of the
     * Android video player to adjust screen brightness (0.02..=1.0), or with a negative value
     * to restore the system/previous brightness when exiting the player.
     */
    @Suppress("unused")
    fun setScreenBrightness(value: Float) {
        runOnUiThread {
            try {
                val lp = window.attributes
                lp.screenBrightness = if (value < 0f) {
                    android.view.WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE
                } else {
                    value.coerceIn(0.02f, 1.0f)
                }
                window.attributes = lp
            } catch (e: Exception) {
                Log.w(TAG, "setScreenBrightness($value) failed: ${e.message}")
            }
        }
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) {
            applyImmersiveMode()
        }
    }

    private fun applyImmersiveMode() {
        WindowCompat.setDecorFitsSystemWindows(window, false)
        val controller = WindowInsetsControllerCompat(window, window.decorView)
        controller.hide(WindowInsetsCompat.Type.systemBars())
        controller.systemBarsBehavior =
            WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
    }

    /**
     * Invoked from Rust (via JNI) when an Android update APK has been downloaded and verified.
     * Launches Android's system PackageInstaller via FileProvider.
     */
    @Suppress("unused")
    fun installApk(apkPath: String) {
        runOnUiThread {
            try {
                val apkFile = File(apkPath)
                if (!apkFile.isFile) {
                    Log.e(TAG, "Update APK not found at $apkPath")
                    Toast.makeText(this, "Update APK not found", Toast.LENGTH_LONG).show()
                    return@runOnUiThread
                }

                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
                    !packageManager.canRequestPackageInstalls()
                ) {
                    Toast.makeText(
                        this,
                        "Allow Velvet to install unknown apps, then tap Restart & Apply again",
                        Toast.LENGTH_LONG
                    ).show()
                    val permIntent = Intent(
                        Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        Uri.parse("package:$packageName")
                    ).apply {
                        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    }
                    startActivity(permIntent)
                    return@runOnUiThread
                }

                val contentUri = FileProvider.getUriForFile(
                    this,
                    "$packageName.fileprovider",
                    apkFile
                )
                val installIntent = Intent(Intent.ACTION_VIEW).apply {
                    setDataAndType(contentUri, "application/vnd.android.package-archive")
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                startActivity(installIntent)
            } catch (e: Exception) {
                Log.e(TAG, "Failed to launch APK installer for $apkPath", e)
                Toast.makeText(
                    this,
                    "Failed to open update installer: ${e.message}",
                    Toast.LENGTH_LONG
                ).show()
            }
        }
    }
}
