pragma Singleton
import Qt.labs.settings

Settings {
    category: "Appearance"
    property bool wallpaperBackground: true
    // "system", "light" or "dark".
    property string colorScheme: "system"
}
