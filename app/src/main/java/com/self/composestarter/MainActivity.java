package com.self.composestarter;

import android.app.NativeActivity;
import android.os.Bundle;
import android.view.View;
import android.view.WindowInsets;

/**
 * NativeActivity that keeps the Rust UI informed of the soft keyboard.
 *
 * Why this class exists
 * ---------------------
 * The whole UI is Rust/egui, but the keyboard height lives only in
 * {@link WindowInsets}. `winit` 0.30 exposes no Android window insets and its
 * `set_ime_cursor_area` is an empty stub, so nothing in the Rust side can
 * discover that the keyboard is covering the bottom of the window — which is
 * why a text field could sit underneath it.
 *
 * With `android:windowSoftInputMode="adjustResize"` the window is *supposed*
 * to shrink, but on many devices (including the one this template was built
 * on) the native window keeps its full height. So instead of relying on a
 * resize, this activity measures the IME inset directly and forwards it to
 * Rust through {@code nativeSetImeHeight}.
 *
 * That is the only Java in the project: ~20 lines, no classes beyond this
 * one, no DEX dependencies besides the framework.
 */
public class MainActivity extends NativeActivity {

    /**
     * Called once the library is loaded ({@link NativeActivity} does this
     * before {@code onStart}), so the native method below is safe to call.
     */
    static {
        System.loadLibrary("main");
    }

    /** Implemented in Rust (rust/src/android.rs). Safe to call from any thread. */
    private static native void nativeSetImeHeight(int px);

    @Override
    public void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        // Report the inset every time the window is laid out, so rotation,
        // multi-window and keyboard changes are all covered.
        getWindow().getDecorView().setOnApplyWindowInsetsListener(
                (View v, WindowInsets insets) -> {
                    int ime = 0;
                    if (android.os.Build.VERSION.SDK_INT >= 30) {
                        ime = insets.getInsets(WindowInsets.Type.ime()).bottom;
                    }
                    nativeSetImeHeight(ime);
                    return insets;
                });
    }
}
