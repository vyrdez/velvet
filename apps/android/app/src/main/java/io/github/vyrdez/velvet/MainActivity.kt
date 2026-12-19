package io.github.vyrdez.velvet

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.util.Log
import android.view.KeyEvent
import android.view.WindowManager
import android.view.inputmethod.InputMethodManager
import android.widget.Toast
import androidx.activity.OnBackPressedCallback
import androidx.core.content.FileProvider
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

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        applyImmersiveMode()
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
        runOnUiThread {
            try {
                val imm = getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
                    ?: return@runOnUiThread
                val view = window.decorView
                if (visible) {
                    view.requestFocus()
                    imm.showSoftInput(view, InputMethodManager.SHOW_IMPLICIT)
                } else {
                    imm.hideSoftInputFromWindow(view.windowToken, 0)
                }
            } catch (e: Exception) {
                Log.w(TAG, "setSoftKeyboardVisible($visible) failed: ${e.message}")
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
