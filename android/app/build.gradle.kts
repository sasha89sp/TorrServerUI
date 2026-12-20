plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

val cargoTomlText = rootProject.file("../Cargo.toml").takeIf { it.isFile }?.readText().orEmpty()
val cargoVersion = Regex("(?m)^\\s*version\\s*=\\s*\"(\\d+)\\.(\\d+)\\.(\\d+)\"")
    .find(cargoTomlText)
    ?.let { "${it.groupValues[1]}.${it.groupValues[2]}.${it.groupValues[3]}" }
    ?: "1.4.0"
val verParts = cargoVersion.split(".").map { it.toIntOrNull() ?: 0 }
val verMajor = verParts.getOrElse(0) { 1 }
val verMinor = verParts.getOrElse(1) { 4 }
val verPatch = verParts.getOrElse(2) { 0 }
val rcNum = System.getenv("ASRX_RC_NUMBER")?.trim()?.toIntOrNull()?.takeIf { it > 0 }
val computedVersionCode =
    verMajor * 10_000_000 + verMinor * 100_000 + verPatch * 1_000 + (rcNum?.coerceIn(1, 998) ?: 999)
val computedVersionName = if (rcNum != null) "$cargoVersion-rc-$rcNum" else cargoVersion

android {
    namespace = "com.torrserverui.app"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.torrserverui.app"
        minSdk = 26
        targetSdk = 35
        versionCode = computedVersionCode
        versionName = computedVersionName

        ndk {
            abiFilters += listOf("arm64-v8a")
        }
    }

    signingConfigs {
        create("release") {
            val ksPath = System.getenv("ANDROID_KEYSTORE_PATH")
            if (!ksPath.isNullOrBlank() && file(ksPath).exists()) {
                storeFile = file(ksPath)
                storePassword = System.getenv("ANDROID_KEYSTORE_PASSWORD") ?: ""
                keyAlias = System.getenv("ANDROID_KEY_ALIAS") ?: ""
                keyPassword = System.getenv("ANDROID_KEY_PASSWORD") ?: ""
            }
        }
    }

    sourceSets {
        getByName("main") {
            jniLibs.srcDirs("src/main/jniLibs")
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            val relSign = signingConfigs.getByName("release")
            signingConfig = if (relSign.storeFile != null) relSign else signingConfigs.getByName("debug")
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

    packaging {
        jniLibs {
            useLegacyPackaging = true
            keepDebugSymbols += "**/*.so"
        }
    }
}

dependencies {
    implementation("androidx.core:core-ktx:1.13.1")
    implementation("androidx.media3:media3-exoplayer:1.4.1")
    implementation("androidx.media3:media3-ui:1.4.1")
    implementation("androidx.media3:media3-exoplayer-hls:1.4.1")
}
