# Madify for Android

A phone version of Madify for Android 13 and later. Pages are rendered by Android System WebView (Chromium). Settings, bookmarks, history, sessions, the ad blocker, translations and the painted wallpapers are the same Rust code as the desktop version; the interface is Java, laid out like Brave for Android.

- **Bars:** address and shield on top; Home, Bookmarks, Search, Tabs and Menu at the bottom. Both hide while you scroll down. Swipe the address bar sideways to change tabs, or down to see them all.
- **Tabs:** a grid with previews. Swipe a card to close it (with Undo), hold and drag to reorder, drop it on another card to make a group. Hold the Tabs button for its menu.
- **Private tabs:** a separate WebView profile without history or screenshots, wiped when the last private tab closes.

## Build

You need the Android SDK (platform 36) with an NDK, JDK 17, and Rust.

```sh
ANDROID_HOME=/path/to/sdk bash android/build.sh   # writes dist/Madify-android.apk
```

The APK is signed with the debug key of the computer that builds it, so updates must be built on the same computer. Set your own key in `app/build.gradle` before giving it to other people.

`ui_test.py` drives the APK on an emulator; GitHub runs it on every push and puts the screenshots on the `ci-shots-android` branch.

## Layout

| Path | What it is |
| --- | --- |
| `core/` | The Rust core and its JNI functions, reusing `../src/{store,lang,scene,shared}.rs` |
| `app/src/main/java/.../MainActivity.java` | The window, bars, home page, menus, downloads and permissions |
| `.../Tab.java` | One tab and its WebView |
| `.../Switcher.java` | The tab grid |
| `.../Pages.java` | Bookmarks, history and settings |

Not included: extensions, Google sign-in, Ember tabs, custom DNS, picture-in-picture, your own wallpaper image, and downloads that a page builds itself (`blob:` addresses).
