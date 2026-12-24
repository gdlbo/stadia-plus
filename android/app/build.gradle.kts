plugins {
    id("com.android.application")
}

val configuredNdkVersion = "30.0.16248370"
val supportedAbis = setOf("arm64-v8a", "armeabi-v7a", "x86_64")
val selectedAbis =
    providers
        .gradleProperty("androidAbis")
        .orElse("arm64-v8a,x86_64")
        .get()
        .split(",")
        .map { it.trim() }
require(selectedAbis.isNotEmpty() && selectedAbis.all { it in supportedAbis } && selectedAbis.distinct().size == selectedAbis.size) {
    "androidAbis must be a comma-separated list of unique supported ABIs: $supportedAbis"
}
val rustProfile = providers.gradleProperty("rustProfile").orElse("release").get()
require(rustProfile in setOf("debug", "release")) { "rustProfile must be debug or release" }
val rustJniDir = layout.buildDirectory.dir("generated/rustJniLibs/$rustProfile/${selectedAbis.sorted().joinToString("-")}")

val gitCommit =
    runCatching {
        providers
            .environmentVariable("GITHUB_SHA")
            .orElse(
                providers.exec { commandLine("git", "rev-parse", "HEAD") }.standardOutput.asText,
            ).map { it.trim().take(7) }
            .get()
    }.getOrDefault("dev").ifBlank { "dev" }

android {
    namespace = "dev.stadia.hidconfig"
    compileSdk = 37
    ndkVersion = configuredNdkVersion

    defaultConfig {
        applicationId = "dev.stadia.hidconfig"
        minSdk = 26
        targetSdk = 37
        versionCode = 1
        versionName = "0.1-$gitCommit"
    }

    splits {
        abi {
            isEnable = true
            reset()
            include(*selectedAbis.toTypedArray())
            isUniversalApk = false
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
            // Explicitly opt in for installable CI artifacts; release is unsigned by default.
            if (providers.gradleProperty("signReleaseWithDebugKey").orNull == "true") {
                signingConfig = signingConfigs.getByName("debug")
            }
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
        sourceCompatibility = JavaVersion.VERSION_21
        targetCompatibility = JavaVersion.VERSION_21
    }

    sourceSets["main"].assets.srcDir("../../shared/ui/licenses")
}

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
        val cargoTargetDir =
            providers
                .environmentVariable("CARGO_TARGET_DIR")
                .orElse(layout.buildDirectory.dir("rust-target").map { it.asFile.absolutePath })
                .get()
        environment("CARGO_TARGET_DIR", cargoTargetDir)
        if ("armeabi-v7a" in selectedAbis && System.getProperty("os.name").startsWith("Windows")) {
            // Skia builds from source for ARMv7. A standalone libclang on Windows
            // needs the NDK's built-in headers in addition to the Android sysroot.
            val clangResources = file("$ndk/toolchains/llvm/prebuilt/windows-x86_64/lib/clang")
            val resources = clangResources.listFiles()?.singleOrNull { it.resolve("include/stddef.h").isFile }
            val key = "BINDGEN_EXTRA_CLANG_ARGS_armv7-linux-androideabi"
            if (resources != null && !providers.environmentVariable(key).isPresent) {
                val path = resources.invariantSeparatorsPath
                environment(key, "-resource-dir=\"$path\" -idirafter \"$path/include\"")
            }
        }
        outputs.dir(rustJniDir)
        // Cargo tracks its own inputs; always let it decide whether to rebuild.
        outputs.upToDateWhen { false }
        val profileArgs = if (rustProfile == "debug") emptyList() else listOf("--release")
        commandLine(
            "cargo",
            "ndk",
            "-P",
            "26",
            *selectedAbis.flatMap { listOf("-t", it) }.toTypedArray(),
            "-o",
            rustJniDir.get().asFile.absolutePath,
            "build",
            "--locked",
            *profileArgs.toTypedArray(),
        )
    }

android.sourceSets["main"].jniLibs.setSrcDirs(listOf(rustJniDir.get().asFile))
tasks.configureEach {
    if (name.startsWith("merge") && name.endsWith("JniLibFolders")) {
        dependsOn(cargoNdkBuild)
    }
}

dependencies {
    implementation("androidx.appcompat:appcompat:1.8.0")
    implementation("androidx.core:core:1.20.0")
    implementation("androidx.games:games-activity:4.4.2")
    testImplementation("junit:junit:4.13.2")
}
