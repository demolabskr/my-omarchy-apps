import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

IntervalWindow {
    id: window
    width: 500
    height: 610
    minimumWidth: 420
    minimumHeight: 580
    title: qsTr("Interval settings")

    Shortcut { sequence: "Escape"; onActivated: window.hide() }
    Shortcut { sequence: "Ctrl+Q"; onActivated: controller.quit() }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 28
        spacing: 9

        Label {
            text: qsTr("Next break")
            color: window.muted
            font.pixelSize: 15
        }
        Label {
            text: backend.resting ? qsTr("On a break") : backend.remaining
            color: window.ink
            font.pixelSize: 48
            font.weight: Font.DemiBold
        }
        RowLayout {
            Layout.fillWidth: true
            Button { text: qsTr("Take a break"); highlighted: true; onClicked: controller.rest() }
            Button { text: qsTr("Restart"); onClicked: controller.restart() }
            Button { text: backend.paused ? qsTr("Resume") : qsTr("Pause"); onClicked: controller.pause() }
        }
        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
        GridLayout {
            columns: 2
            rowSpacing: 5
            columnSpacing: 16
            Layout.fillWidth: true
            Label { text: qsTr("Reminder interval"); color: window.ink }
            SpinBox {
                from: 1
                to: 240
                value: backend.minutes
                editable: true
                Layout.fillWidth: true
                Accessible.name: qsTr("Reminder interval in minutes")
                onValueModified: backend.minutes = value
            }
            Label { text: qsTr("Appearance"); color: window.ink }
            ComboBox {
                Layout.fillWidth: true
                model: [qsTr("System"), qsTr("Light"), qsTr("Dark")]
                currentIndex: backend.themeMode
                onActivated: backend.themeMode = currentIndex
            }
            Label { text: qsTr("Tray countdown"); color: window.ink }
            ComboBox {
                Layout.fillWidth: true
                model: [qsTr("Always"), qsTr("Last five minutes"), qsTr("Icon only")]
                currentIndex: backend.trayMode
                onActivated: backend.trayMode = currentIndex
            }
        }
        CheckBox { text: qsTr("Show breaks on every monitor"); checked: backend.allScreens; onToggled: backend.allScreens = checked }
        CheckBox {
            text: qsTr("Start at login")
            checked: backend.autostart
            onToggled: {
                backend.autostart = checked
                checked = Qt.binding(function() { return backend.autostart })
            }
        }
        Label { Layout.fillWidth: true; visible: text.length > 0; text: backend.settingsError; color: window.ink; wrapMode: Text.WordWrap }
        Item { Layout.fillHeight: true }
        Button { text: qsTr("Activity dashboard"); flat: true; onClicked: controller.dashboard() }
    }
}
