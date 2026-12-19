import java.io.File

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

val requestedAbi: String? = project.findProperty("abiFilter")?.toString()?.trim()?.takeIf { it.isNotEmpty() }

android {
    namespace = "io.github.vyrdez.velvet"
    compileSdk = 35

    defaultConfig {
        applicationId = "io.github.vyrdez.velvet"
        minSdk = 26
        targetSdk = 35
        versionCode = 10303
        versionName = "1.3.3"

        ndk {
            if (requestedAbi != null) {
                abiFilters += requestedAbi
            } else {
                abiFilters += listOf("arm64-v8a")
            }
        }
    }

    val keystorePath = System.getenv("VELVET_KEYSTORE_PATH")
        ?: rootProject.file("velvet-release.keystore").absolutePath
    val keystoreFile = File(keystorePath)

    signingConfigs {
        if (keystoreFile.exists()) {
            create("release") {
                storeFile = keystoreFile
                storePassword = System.getenv("VELVET_KEYSTORE_PASS") ?: "velvet-release-keystore"
                keyAlias = System.getenv("VELVET_KEY_ALIAS") ?: "velvet"
                keyPassword = System.getenv("VELVET_KEY_PASS") ?: "velvet-release-keystore"
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            isShrinkResources = false
            if (keystoreFile.exists()) {
                signingConfig = signingConfigs.getByName("release")
            } else {
                signingConfig = signingConfigs.getByName("debug")
            }
        }
        debug {
            isDebuggable = true
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    packaging {
        jniLibs {
            useLegacyPackaging = false
        }
    }
}

dependencies {
    implementation("androidx.games:games-activity:3.0.5")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("androidx.core:core-ktx:1.15.0")
}
