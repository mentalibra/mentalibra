import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "org.mentalibra.push"
    compileSdk = 36

    defaultConfig {
        minSdk = 26
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_1_8
        targetCompatibility = JavaVersion.VERSION_1_8
    }
}

kotlin {
    compilerOptions {
        jvmTarget = JvmTarget.JVM_1_8
    }
}

dependencies {
    implementation("androidx.core:core-ktx:1.9.0")
    // UnifiedPush connector (Apache-2.0), from Maven Central. It uses Tink
    // (Apache-2.0) for Web Push decryption; no Google Play Services.
    implementation("org.unifiedpush.android:connector:3.3.6")
    implementation(project(":tauri-android"))
}
