plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}
android {
    namespace = "com.geopolit.game"
    compileSdk = 35
    defaultConfig {
        applicationId = "com.geopolit.game"
        minSdk = 24
        targetSdk = 35
        versionCode = 2
        versionName = "2.0"
        ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a", "x86_64") }
    }
    // one fixed key for every build (the debug key was made anew on each CI machine, so a new APK could not be
    // installed over the last one)
    signingConfigs {
        create("geo") {
            storeFile = file("signing/geopolit.jks")
            storePassword = "geopolit"
            keyAlias = "geopolit"
            keyPassword = "geopolit"
        }
    }
    buildTypes { release { isMinifyEnabled = false; signingConfig = signingConfigs.getByName("geo") } }
    compileOptions { sourceCompatibility = JavaVersion.VERSION_17; targetCompatibility = JavaVersion.VERSION_17 }
    kotlinOptions { jvmTarget = "17" }
    androidResources { noCompress += listOf("json", "bin") }
    sourceSets["main"].jniLibs.srcDirs("src/main/jniLibs")
}
