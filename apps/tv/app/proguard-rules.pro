# Keep Velvet JNI bridge methods for libvelvet_core.so (arm64-v8a)
-keep class com.velvet.tv.data.VelvetNativeJni {
    native <methods>;
}

# Keep Kotlinx Serialization models
-keepattributes *Annotation*, InnerClasses
-dontnote kotlinx.serialization.AnnotationsKt
-keepclassmembers class com.velvet.tv.model.** {
    *** Companion;
}
-keepclasseswithmembers class com.velvet.tv.model.** {
    kotlinx.serialization.KSerializer serializer(...);
}
