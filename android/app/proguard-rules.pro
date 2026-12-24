# These Kotlin classes expose static methods whose names and descriptors Rust
# resolves at runtime.
-keep class dev.stadia.hidconfig.platform.NativeBridge { *; }
-keep class dev.stadia.hidconfig.UsbHid { *; }
-keep class dev.slint.android.** { *; }

# btleplug (with its vendored jni-utils helpers) creates these objects and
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
