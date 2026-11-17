# R8 rules for the release build (enabled in app/build.gradle: enableProguardInReleaseBuilds).
#
# What is already covered, so it is not repeated here:
#  - react-android ships rules that keep @DoNotStrip classes and members, every NativeModule and JavaScriptModule, @ReactProp setters, the
#    bridge and TurboModule packages, and every `native` method.
#  - react-native-screens, react-native-gesture-handler and react-native-svg ship consumer rules of their own.
# What follows is only what a library needs and does not ship: the Java side of its JNI bindings. The C++ code finds these classes and
# their members by name (fbjni descriptors such as "Lcom/swmansion/...;"), so R8 must neither rename nor remove them. A rename would
# not fail the build; the app would crash at the first call from native code.

# 1. Skia: the Java classes that libreactnativeskia.so binds to (SkiaManager, PlatformContext, SkiaPictureView)
-keep class com.reactnative.skia.** { *; }

# 2. Reanimated and Worklets (the engine runtime runs on Worklets): native proxies, schedulers and callbacks that C++ calls back into.
#    Both libraries document this rule for release builds; the two TurboModule/Fabric packages are kept because their C++ uses them too.
-keep class com.swmansion.reanimated.** { *; }
-keep class com.swmansion.worklets.** { *; }
-keep class com.facebook.react.turbomodule.** { *; }
-keep class com.facebook.react.fabric.** { *; }

# 3. react-native-screens: NativeProxy and the dummy-layout helper are looked up by name from libreact-native-screens.so
-keep class com.swmansion.rnscreens.NativeProxy { *; }
-keep class com.swmansion.rnscreens.utils.ScreenDummyLayoutHelper { *; }

# 4. Warnings for classes that exist only in optional or JVM-only paths (nothing to keep; the code is not reachable on Android)
-dontwarn javax.annotation.**
-dontwarn org.codehaus.mojo.animal_sniffer.**
