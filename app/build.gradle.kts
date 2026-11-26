plugins {
    alias(libs.plugins.android.application)
}

// The UI is 100% Rust/egui. Gradle's only job here is to package the
// cross-compiled `libmain.so` (produced by build-rust.sh for
// aarch64-linux-android) into the APK's jniLibs, and zip up the APK.

android {
    namespace = "com.self.composestarter"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.self.composestarter"
        minSdk = 24
        targetSdk = 35
        versionCode = 2
        versionName = "2.0"
        ndk {
            abiFilters += "arm64-v8a"
        }
    }

    // Ship the prebuilt .so; don't let AGP strip it.
    packaging {
        jniLibs {
            useLegacyPackaging = true
            keepDebugSymbols += "**/*.so"
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
        }
    }

    sourceSets {
        getByName("main") {
            // libmain.so is copied here by build-rust.sh
            jniLibs.srcDirs("src/main/jniLibs")
        }
    }

    buildFeatures {
        buildConfig = false
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}
