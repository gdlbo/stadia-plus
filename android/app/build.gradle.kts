plugins {
    id("com.android.application")
}

android {
    namespace = "dev.stadia.hidconfig"
    compileSdk = 34
    ndkVersion = "27.2.12479018"

    defaultConfig {
        applicationId = "dev.stadia.hidconfig"
        minSdk = 26
        targetSdk = 34
        versionCode = 1
        versionName = "0.1"
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets["main"].jniLibs.srcDirs("src/main/jniLibs")
}

// Build the Rust cdylib for Android with cargo-ndk before packaging.
// Slint's build script needs ANDROID_JAR/ANDROID_HOME to compile its Java helper.
val cargoNdkBuild = tasks.register<Exec>("cargoNdkBuild") {
    workingDir = file("../rust")
    val sdk = android.sdkDirectory.absolutePath
    val ndk = file("$sdk/ndk/27.2.12479018").absolutePath
    environment("ANDROID_HOME", sdk)
    environment("ANDROID_SDK_ROOT", sdk)
    environment("ANDROID_NDK_HOME", ndk)
    environment("ANDROID_NDK_ROOT", ndk)
    environment("ANDROID_JAR", "$sdk/platforms/android-34/android.jar")
    System.getenv("JAVA_HOME")?.let { environment("JAVA_HOME", it) }
    commandLine(
        "cargo", "ndk",
        "-t", "arm64-v8a",
        "-o", "${projectDir}/src/main/jniLibs",
        "build", "--locked", "--release"
    )
}

tasks.named("preBuild").configure { dependsOn(cargoNdkBuild) }
