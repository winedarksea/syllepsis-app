import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("rust")
}

val tauriProperties = Properties().apply {
    val propFile = file("tauri.properties")
    if (propFile.exists()) {
        propFile.inputStream().use { load(it) }
    }
}

// Upload-key signing material, written by CI from the ANDROID_* secrets (see
// .github/workflows/android.yml). The file is gitignored; without it, release packaging fails
// in the taskGraph guard below instead of producing an unsigned artifact.
val keystorePropertiesFile = rootProject.file("keystore.properties")
val keystoreProperties = Properties().apply {
    if (keystorePropertiesFile.exists()) {
        keystorePropertiesFile.inputStream().use { load(it) }
    }
}

// Release packaging must never silently emit an unsigned artifact that Play would reject. Debug
// tasks are not matched, so local debug builds still work without keystore.properties.
val releasePackagingTaskNamePattern = Regex("(assemble|bundle).*Release")
gradle.taskGraph.whenReady { graph ->
    val releasePackagingRequested = graph.allTasks.any { releasePackagingTaskNamePattern.matches(it.name) }
    if (releasePackagingRequested && !keystorePropertiesFile.exists()) {
        throw GradleException(
            "Release packaging is requested but ${keystorePropertiesFile.path} is missing, so the " +
                "artifact would be unsigned. Create it from the ANDROID_* secrets (see docs/android.md), " +
                "or build a debug variant instead."
        )
    }
}

// tauri-cli copies bundled resources (the plugins/ directory) into src/main/assets from the
// rustBuild* tasks and never removes entries for plugins deleted since the last build. Clearing
// the directory before that copy keeps the APK in step with the current plugins/dist output.
val clearStaleBundledPluginAssetsTask = tasks.register<Delete>("clearStaleBundledPluginAssets") {
    delete(layout.projectDirectory.dir("src/main/assets/plugins"))
}
tasks.matching { it.name.startsWith("rustBuild") }.configureEach {
    dependsOn(clearStaleBundledPluginAssetsTask)
}

android {
    compileSdk = 36
    namespace = "com.syllepsis.app"
    defaultConfig {
        manifestPlaceholders["usesCleartextTraffic"] = "false"
        applicationId = "com.syllepsis.app"
        minSdk = 31
        targetSdk = 36
        versionCode = tauriProperties.getProperty("tauri.android.versionCode", "1").toInt()
        versionName = tauriProperties.getProperty("tauri.android.versionName", "1.0")
    }
    signingConfigs {
        create("release") {
            if (keystorePropertiesFile.exists()) {
                storeFile = file(keystoreProperties["storeFile"] as String)
                storePassword = keystoreProperties["storePassword"] as String
                keyAlias = keystoreProperties["keyAlias"] as String
                keyPassword = keystoreProperties["keyPassword"] as String
            }
        }
    }
    buildTypes {
        getByName("debug") {
            manifestPlaceholders["usesCleartextTraffic"] = "true"
            isDebuggable = true
            isJniDebuggable = true
            isMinifyEnabled = false
            packaging {                jniLibs.keepDebugSymbols.add("*/arm64-v8a/*.so")
                jniLibs.keepDebugSymbols.add("*/armeabi-v7a/*.so")
                jniLibs.keepDebugSymbols.add("*/x86/*.so")
                jniLibs.keepDebugSymbols.add("*/x86_64/*.so")
            }
        }
        getByName("release") {
            // Unconditional: the taskGraph guard above rejects release packaging without signing
            // material, so this never silently produces an unsigned build.
            signingConfig = signingConfigs.getByName("release")
            isMinifyEnabled = true
            // shrinkResources is only legal with minify, which is enabled above.
            isShrinkResources = true
            // Keep symbols in the AAB so Play can symbolicate native crashes from Rust code.
            ndk {
                debugSymbolLevel = "SYMBOL_TABLE"
            }
            proguardFiles(
                *fileTree(".") { include("**/*.pro") }
                    .plus(getDefaultProguardFile("proguard-android-optimize.txt"))
                    .toList().toTypedArray()
            )
        }
    }
    kotlinOptions {
        jvmTarget = "1.8"
    }
    buildFeatures {
        buildConfig = true
    }
}

rust {
    rootDirRel = "../../../"
}

dependencies {
    // Required by reqwest's Rustls verifier to validate HTTPS certificates against Android's
    // system trust store. The Maven repository below is supplied by Cargo's matching crate.
    // Pinned, not latest.release: the AAR must match the rustls-platform-verifier-android crate
    // version in Cargo.lock, and a floating version would let the Java side drift from the JNI side.
    implementation("rustls:rustls-platform-verifier:0.1.1")
    implementation("androidx.webkit:webkit:1.14.0")
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.activity:activity-ktx:1.10.1")
    implementation("com.google.android.material:material:1.12.0")
    implementation("androidx.lifecycle:lifecycle-process:2.10.0")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.1.4")
    androidTestImplementation("androidx.test.espresso:espresso-core:3.5.0")
}

apply(from = "tauri.build.gradle.kts")
