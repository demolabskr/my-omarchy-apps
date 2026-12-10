import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

IntervalWindow {
    id: window
    width: 750
    height: 650
    minimumWidth: 450
    minimumHeight: 450
    title: qsTr("Activity dashboard")
    readonly property var states: [qsTr("Running"), qsTr("Resting"), qsTr("Paused"), qsTr("Locked"), qsTr("Sleeping"), qsTr("Offline"), qsTr("Unknown")]
    readonly property var colors: [theme.accent, "#449c82", "#d3a159", "#9380ba", "#6c83b9", "#929b9e", "#ca737c"]
    Shortcut { sequence: "Escape"; onActivated: window.hide() }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 23
        spacing: 12
        RowLayout {
            Layout.fillWidth: true
            Label { Layout.fillWidth: true; text: backend.selectedDate; color: window.ink; font.pixelSize: 22 }
            ToolButton { text: qsTr("Previous"); onClicked: backend.changeDay(-1) }
            ToolButton { text: qsTr("Today"); onClicked: backend.today() }
            ToolButton { text: qsTr("Next"); enabled: backend.canSeeNextDay; onClicked: backend.changeDay(1) }
        }
        Label { text: qsTr("Daily timeline"); color: window.ink; font.weight: Font.DemiBold }
        Rectangle {
            id: dailyTrack
            Layout.fillWidth: true
            Layout.preferredHeight: 14
            color: window.panel
            Repeater {
                model: backend.dayBars
                Rectangle {
                    required property var modelData
                    x: dailyTrack.width * modelData.start
                    width: Math.max(1, dailyTrack.width * modelData.length)
                    height: dailyTrack.height
                    color: window.colors[modelData.state]
                }
            }
        }
        GridLayout {
            Layout.fillWidth: true
            columns: 3
            Repeater {
                model: backend.totals
                Label {
                    required property int index
                    required property var modelData
                    Layout.fillWidth: true
                    color: window.colors[index]
                    text: window.states[index] + "  " + Number(modelData).toFixed(0) + " " + qsTr("min")
                }
            }
        }
        Label { text: qsTr("Last seven days"); color: window.ink; font.weight: Font.DemiBold }
        Repeater {
            model: backend.week
            RowLayout {
                id: weekRow
                required property var modelData
                Layout.fillWidth: true
                Label { text: weekRow.modelData.day; color: window.muted; Layout.preferredWidth: 45 }
                Rectangle {
                    id: weekTrack
                    Layout.fillWidth: true
                    Layout.preferredHeight: 9
                    color: window.panel
                    Repeater {
                        model: weekRow.modelData.minutes
                        Rectangle {
                            required property int index
                            required property var modelData
                            x: weekTrack.width * weekRow.modelData.minutes.slice(0, index).reduce(function(a, b) { return a + b }, 0) / 1440
                            width: weekTrack.width * modelData / 1440
                            height: weekTrack.height
                            color: window.colors[index]
                        }
                    }
                }
                Label { text: qsTr("%1 breaks").arg(weekRow.modelData.rests); color: window.muted; Layout.preferredWidth: 54 }
            }
        }
        Label { text: qsTr("Event history"); color: window.ink; font.weight: Font.DemiBold }
        Label { visible: backend.dayEvents.length === 0; text: qsTr("No events for this date"); color: window.muted }
        ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            ListView {
                clip: true
                model: backend.dayEvents
                delegate: RowLayout {
                    required property var modelData
                    width: ListView.view.width
                    Label { text: modelData.time; color: window.muted; Layout.preferredWidth: 52 }
                    Label { text: modelData.event; color: window.ink; textFormat: Text.PlainText; Layout.fillWidth: true; elide: Text.ElideRight }
                }
            }
        }
        Label { visible: backend.historyError.length > 0; text: backend.historyError; color: window.ink }
    }
}
