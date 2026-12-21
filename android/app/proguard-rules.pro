# MainActivity is launched from the manifest and its methods are called by the
# Rust library through JNI method names.
-keep class dev.stadia.hidconfig.MainActivity { *; }
-keep class dev.stadia.hidconfig.UsbHid { *; }

# jni-utils and the Android btleplug backend create these helper objects and
# resolve their methods from Rust-side class and method names.
-keep class io.github.gedgygedgy.rust.** { *; }
-keep class com.nonpolynomial.btleplug.android.** { *; }

# Preserve native declarations and their descriptors if a class is otherwise
# optimized by R8.
-keepclasseswithmembernames,includedescriptorclasses class * {
    native <methods>;
}

# Keep JNI signatures and runtime annotations used by the bridge.
-keepattributes *Annotation*,Signature,InnerClasses,EnclosingMethod

# Rust ships the native library inside the APK and loads it explicitly.
-keepnames class dev.stadia.hidconfig.MainActivity
