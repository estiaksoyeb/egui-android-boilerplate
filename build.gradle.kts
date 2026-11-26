// Top-level build file. The app is 100% native (Rust + egui), so we only need
// the Android application plugin — no Kotlin/Compose plugins at all.
plugins {
    alias(libs.plugins.android.application) apply false
    alias(libs.plugins.android.library) apply false
}

tasks.register<Delete>("clean") {
    delete(rootProject.layout.buildDirectory)
}
