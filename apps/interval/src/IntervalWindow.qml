import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material

ApplicationWindow {
    id: window
    visible: false
    readonly property bool lightMode: backend.themeMode === 1 || (backend.themeMode === 0 && theme.light)
    readonly property color ink: backend.themeMode === 0 ? theme.foreground : (lightMode ? "#202522" : "#e9eee8")
    readonly property color muted: Qt.rgba(ink.r, ink.g, ink.b, 0.68)
    readonly property color panel: Qt.rgba(ink.r, ink.g, ink.b, 0.065)
    readonly property color line: Qt.rgba(ink.r, ink.g, ink.b, 0.20)
    readonly property color accent: theme.accent
    color: backend.themeMode === 0 ? theme.background : (lightMode ? "#fafaf7" : "#161a17")
    Material.theme: lightMode ? Material.Light : Material.Dark
    Material.accent: accent
    Material.background: color
    Material.foreground: ink
}
