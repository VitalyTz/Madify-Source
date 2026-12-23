# Madify for Android (work in progress)

Not installable yet: the Java interface is not written.

Done: `core/` (Rust core over JNI, reuses `../src/{store,lang,scene,shared}.rs`), Gradle project, manifest, icons, `build.sh`.

To do in `app/src/main/java/io/github/vitalytz/madify/`:

- `Core.java`: loads `libmadify.so`; static natives `open(dir)`, `call(cmd, json)`, `tr(key)`, `blocked(url)`, `paint(scene, hour, w, h)`. Commands are listed in `core/src/lib.rs`.
- `MainActivity.java` and views, laid out like Brave for Android: address pill and shield on top; bottom toolbar with Home, Bookmarks, Search, Tabs (count), Menu.
- Tabs like Brave: two-column card grid with previews; swipe to close with undo; drag onto a card to group; bottom controls (tabs/private switch, + in the centre, menu, "Search your tabs"); long-press on Tabs for New tab, New private tab, Close tab, Add tab to group; group strip above the toolbar; a tab opened from a link closes on Back and returns to its parent.
- Private tabs: a separate `androidx.webkit` profile per private session, stale ones deleted at start; no history, no saved previews, `FLAG_SECURE`.
- New interface strings go in `../assets/lang.txt`; the core test `semua_kunci_java_ada` checks them and fails until the Java code exists.
- A GitHub workflow that runs the APK on an emulator (this needs KVM).
