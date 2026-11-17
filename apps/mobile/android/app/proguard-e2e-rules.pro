# Extra R8 rules for the e2eRelease build type ONLY (Detox on a minified build). The shipping release never reads this file.
#
# Why they are needed: Detox's instrumentation APK loads into the app's process and finds the app's React Native internals by name
# with reflection, and its own libraries (androidx.test, Kotlin, OkHttp) are left out of the test APK because the app is assumed to
# carry them. R8 removes whatever the app itself does not use, so the first run died with
# "NoClassDefFoundError: androidx.tracing.Trace" before the app reported ready. The list below is what the test APK references
# but does not define (measured with dexdump on app-e2eRelease-androidTest.apk), minus the framework.

# 1. Libraries the test APK relies on the app to carry
-keep class androidx.tracing.** { *; }
-keep class androidx.concurrent.futures.** { *; }
-keep class androidx.viewpager.** { *; }
-keep class androidx.recyclerview.** { *; }
-keep class androidx.drawerlayout.** { *; }
# Detox's view matchers look for a NavigationView by class name (Material is otherwise unused by the app, so R8 drops it)
-keep class com.google.android.material.navigation.NavigationView { *; }
-keep class kotlin.** { *; }
-keep class kotlinx.coroutines.** { *; }
-keep class org.jetbrains.kotlin.** { *; }
-keep class okhttp3.** { *; }
-keep class okio.** { *; }

# 2. React Native internals Detox reads by class and field name, to know when the app is idle (timers, animations, network, UI queue)
#    This is the set of `import com.facebook.react...` lines in Detox's own Android source (node_modules/detox/android/detox/src), kept with
#    their members; `**` also keeps the inner classes. A class that is kept but has an unused member would otherwise lose that member too.
-keep class com.facebook.react.ReactApplication** { *; }
-keep class com.facebook.react.ReactHost** { *; }
-keep class com.facebook.react.ReactInstanceEventListener** { *; }
-keep class com.facebook.react.ReactInstanceManager** { *; }
-keep class com.facebook.react.ReactNativeHost** { *; }
-keep class com.facebook.react.animated.NativeAnimatedModule** { *; }
-keep class com.facebook.react.animated.NativeAnimatedNodesManager** { *; }
-keep class com.facebook.react.bridge.Arguments** { *; }
-keep class com.facebook.react.bridge.CatalystInstance** { *; }
-keep class com.facebook.react.bridge.JavaOnlyMap** { *; }
-keep class com.facebook.react.bridge.ReactMarker** { *; }
-keep class com.facebook.react.bridge.ReactMarkerConstants** { *; }
-keep class com.facebook.react.defaults.DefaultNewArchitectureEntryPoint** { *; }
-keep class com.facebook.react.modules.core.DeviceEventManagerModule** { *; }
-keep class com.facebook.react.modules.core.JavaTimerManager** { *; }
-keep class com.facebook.react.modules.core.TimingModule** { *; }
-keep class com.facebook.react.modules.network.NetworkingModule** { *; }
-keep class com.facebook.react.modules.systeminfo.ReactNativeVersion** { *; }
-keep class com.facebook.react.runtime.** { *; }
-keep class com.facebook.react.uimanager.NativeViewHierarchyManager** { *; }
-keep class com.facebook.react.uimanager.ReactStylesDiffMap** { *; }
-keep class com.facebook.react.uimanager.UIManagerHelper** { *; }
-keep class com.facebook.react.uimanager.UIViewOperationQueue** { *; }
-keep class com.facebook.react.uimanager.common.UIManagerType** { *; }
-keep class com.facebook.react.uimanager.events.** { *; }
-keep class com.facebook.react.views.scroll.ReactHorizontalScrollView** { *; }
-keep class com.facebook.react.views.scroll.ReactScrollView** { *; }

# 2b. Detox calls into React Native's classes and methods by their real names well beyond the list above (the second run died on
#     ReactHost.getCurrentReactContext, which R8 had renamed). -keepnames keeps the names of whatever survives shrinking, so React Native is
#     still shrunk but not renamed in this build. The shipping bundle renames it; the libraries with JNI bindings stay renamed here too.
-keepnames class com.facebook.react.** { *; }

# 3. The app's entry point, which DetoxTest launches by name
-keep class app.viewdocs.mobile.MainActivity { *; }
