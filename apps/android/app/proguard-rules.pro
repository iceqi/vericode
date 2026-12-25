# Keep Room and Vericode LAN protocol structures intact
-keep class dev.vericode.android.data.** { *; }
-keep class dev.vericode.android.network.** { *; }

# Google Tink (pulled in by androidx.security:security-crypto) references compile-only ErrorProne annotations
-dontwarn com.google.errorprone.annotations.**
-dontwarn javax.annotation.**
-dontwarn org.codehaus.mojo.animal_sniffer.**
