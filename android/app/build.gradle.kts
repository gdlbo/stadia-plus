plugins {
    id("com.android.application")
}

val configuredNdkVersion = "29.0.14206865"

android {
    namespace = "dev.stadia.hidconfig"
    compileSdk = 36
    ndkVersion = configuredNdkVersion

    defaultConfig {
        applicationId = "dev.stadia.hidconfig"
        minSdk = 26
        targetSdk = 36
        versionCode = 1
        versionName = "0.1"

        // cargoNdkBuild produces these two ABIs. Avoid packaging empty native
        // library directories for other architectures.
        ndk {
            abiFilters += "arm64-v8a"
            abiFilters += "armeabi-v7a"
        }
    }

    splits {
        abi {
            isEnable = true
            reset()
            include("arm64-v8a", "armeabi-v7a")
            isUniversalApk = true
        }
    }

    buildTypes {
        debug {
            isMinifyEnabled = false
            isShrinkResources = false
        }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            // CI uses the standard debug keystore so the artifact is installable
            // without keeping production signing credentials in the repository.
            signingConfig = signingConfigs.getByName("debug")
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
        }
    }

    packaging {
        resources {
            excludes +=
                setOf(
                    "META-INF/AL2.0",
                    "META-INF/LGPL2.1",
                    "META-INF/LICENSE*",
                    "META-INF/NOTICE*",
                )
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets["main"].jniLibs.srcDirs("src/main/jniLibs")
    sourceSets["main"].assets.srcDir("../../shared/ui/licenses")
}

// Build the Rust cdylib for Android with cargo-ndk before packaging.
// Slint's build script needs ANDROID_JAR/ANDROID_HOME to compile its Java helper.
val cargoNdkBuild =
    tasks.register<Exec>("cargoNdkBuild") {
        workingDir = file("../rust")
        val sdk =
            androidComponents.sdkComponents.sdkDirectory
                .get()
                .asFile.absolutePath
        val ndk = file("$sdk/ndk/$configuredNdkVersion").absolutePath
        environment("ANDROID_HOME", sdk)
        environment("ANDROID_SDK_ROOT", sdk)
        environment("ANDROID_NDK_HOME", ndk)
        environment("ANDROID_NDK_ROOT", ndk)
        environment("ANDROID_NDK", ndk)
        environment("ANDROID_JAR", "$sdk/platforms/android-36/android.jar")
        System.getenv("JAVA_HOME")?.let { environment("JAVA_HOME", it) }
        val rustProfile = providers.gradleProperty("rustProfile").orElse("release").get()
        val profileArgs = if (rustProfile == "debug") emptyList() else listOf("--release")
        val targets = listOf("arm64-v8a", "armeabi-v7a")
        commandLine(
            "cargo",
            "ndk",
            "-P",
            "26",
            *targets.flatMap { listOf("-t", it) }.toTypedArray(),
            "-o",
            "$projectDir/src/main/jniLibs",
            "build",
            "--locked",
            *profileArgs.toTypedArray(),
        )
    }

tasks.named("preBuild").configure { dependsOn(cargoNdkBuild) }
