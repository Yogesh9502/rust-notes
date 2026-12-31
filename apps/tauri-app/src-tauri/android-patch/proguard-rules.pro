# Keep RustNotesBridge methods called from WebView JavaScript
-keepattributes JavascriptInterface
-keepclassmembers class com.rustnotes.app.RustNotesBridge {
    @android.webkit.JavascriptInterface <methods>;
}
-keep class com.rustnotes.app.RustNotesBridge { *; }
-keep class com.rustnotes.app.MainActivity { *; }
