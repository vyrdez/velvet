plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
    id("org.jetbrains.kotlin.plugin.serialization")
}

val velvetServerUrl: String = (project.findProperty("VELVET_SERVER_URL") as String?)
    ?: System.getenv("VELVET_SERVER_URL")
    ?: "http://192.168.1.100:47900"

val tmdbApiKey: String = (project.findProperty("TMDB_API_KEY") as String?)
    ?: System.getenv("TMDB_API_KEY")
    ?: ""

android {
    namespace = "com.velvet.tv"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.velvet.tv"
        minSdk = 26
        targetSdk = 35
        versionCode = 1
        versionName = "0.1.0"

        val requestedAbi = project.findProperty("abiFilter")
            ?.toString()
            ?.trim()
            ?.takeIf { it.isNotEmpty() && it != "both" }
        ndk {
            if (requestedAbi != null) {
                abiFilters += requestedAbi
            } else {
                abiFilters += listOf("arm64-v8a", "x86_64")
            }
        }

        buildConfigField("String", "VELVET_SERVER_URL", "\"$velvetServerUrl\"")
        buildConfigField("String", "TMDB_API_KEY", "\"$tmdbApiKey\"")
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
        }
        debug {
            isMinifyEnabled = false
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    packaging {
        resources {
            excludes += "/META-INF/{AL2.0,LGPL2.1}"
        }
    }
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2024.10.01")
    implementation(composeBom)

    // Core AndroidX & Activity
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.7")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.8.7")
    implementation("androidx.activity:activity-compose:1.9.3")

    // Jetpack Compose UI + TV Material & Foundation (TvLazyRow / TvLazyColumn)
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-graphics")
    implementation("androidx.compose.ui:ui-tooling-preview")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material:material-icons-extended")
    implementation("androidx.tv:tv-material:1.0.0")
    implementation("androidx.tv:tv-foundation:1.0.0-alpha11")

    // Navigation
    implementation("androidx.navigation:navigation-compose:2.8.5")

    // Media3 ExoPlayer 1.5+ (4K HDR10 / Dolby Vision hardware passthrough)
    val media3Version = "1.5.1"
    implementation("androidx.media3:media3-exoplayer:$media3Version")
    implementation("androidx.media3:media3-exoplayer-hls:$media3Version")
    implementation("androidx.media3:media3-ui:$media3Version")
    implementation("androidx.media3:media3-common:$media3Version")

    // Networking & Serialization
    implementation("com.squareup.okhttp3:okhttp:4.12.0")
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.7.3")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")

    // Images (Posters & 4K Backdrops)
    implementation("io.coil-kt:coil-compose:2.7.0")

    testImplementation("junit:junit:4.13.2")

    debugImplementation("androidx.compose.ui:ui-tooling")
}
