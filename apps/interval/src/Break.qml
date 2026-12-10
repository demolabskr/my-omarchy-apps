import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

IntervalWindow {
    id: window
    width: 920
    height: 790
    title: qsTr("Interval break")
    property bool useWon: false
    property var points: []
    FontLoader { id: breakFont; source: "qrc:/Aggro-M.ttf" }

    function updateChart() {
        points = backend.marketChart(useWon)
        graph.requestPaint()
        chartSource.text = backend.chartSource(useWon)
    }

    onUseWonChanged: updateChart()
    Component.onCompleted: updateChart()
    Connections { target: backend; function onMarketChanged() { window.updateChart() } }
    Shortcut { sequence: "Escape"; onActivated: controller.snooze() }
    onClosing: function(event) {
        event.accepted = false
        controller.restart()
    }

    ScrollView {
        id: scroll
        anchors.fill: parent
        contentWidth: availableWidth
        ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
        Item {
            width: scroll.availableWidth
            height: Math.max(scroll.availableHeight, content.implicitHeight + 48)
            ColumnLayout {
                id: content
                width: Math.min(parent.width - 48, 800)
                anchors.centerIn: parent
                spacing: 15
                Label {
                    Layout.alignment: Qt.AlignHCenter
                    text: qsTr("Time for a break") + "  ·  " + backend.elapsedRest
                    color: window.muted
                    font.pixelSize: 14
                }
                Label {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    textFormat: Text.PlainText
                    text: backend.restTitle
                    color: window.ink
                    font.family: breakFont.name
                    font.pixelSize: window.width < 900 ? 32 : 46
                    font.weight: Font.DemiBold
                }
                Label {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    text: backend.restDetail
                    color: window.muted
                    font.pixelSize: 15
                }
                RowLayout {
                    Layout.alignment: Qt.AlignHCenter
                    Button { text: qsTr("Restart timer"); highlighted: true; onClicked: controller.restart() }
                    Button { text: qsTr("Snooze 5 minutes"); onClicked: controller.snooze() }
                }
                Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
                RowLayout {
                    Layout.fillWidth: true
                    Label { Layout.fillWidth: true; text: qsTr("Bitcoin"); color: window.ink; font.pixelSize: 19; font.weight: Font.DemiBold }
                    ToolButton { text: qsTr("Refresh"); onClicked: backend.refreshMarket() }
                }
                RowLayout {
                    id: priceRow
                    Layout.fillWidth: true
                    ColumnLayout {
                        Layout.preferredWidth: (priceRow.width - priceRow.spacing) / 2
                        Layout.fillWidth: true
                        Label { text: "BTC / USDT"; color: window.muted }
                        Label { text: backend.usd; color: window.ink; font.pixelSize: 25 }
                        Label { text: backend.usdSource; color: window.muted }
                    }
                    ColumnLayout {
                        Layout.preferredWidth: (priceRow.width - priceRow.spacing) / 2
                        Layout.fillWidth: true
                        Label { text: "BTC / KRW"; color: window.muted }
                        Label { text: backend.won; color: window.ink; font.pixelSize: 25 }
                        Label { text: backend.wonSource; color: window.muted }
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    Label { Layout.fillWidth: true; text: qsTr("Last seven days"); color: window.muted }
                    TabBar {
                        Layout.preferredWidth: 150
                        currentIndex: window.useWon ? 1 : 0
                        onCurrentIndexChanged: window.useWon = currentIndex === 1
                        TabButton { text: "USDT" }
                        TabButton { text: "KRW" }
                    }
                }
                Canvas {
                    id: graph
                    Layout.fillWidth: true
                    Layout.preferredHeight: 76
                    onWidthChanged: requestPaint()
                    onHeightChanged: requestPaint()
                    onPaint: {
                        const ctx = getContext("2d")
                        ctx.reset()
                        ctx.strokeStyle = window.line
                        ctx.lineWidth = 1
                        for (let i = 1; i < 4; i++) {
                            ctx.beginPath()
                            ctx.moveTo(0, height * i / 4)
                            ctx.lineTo(width, height * i / 4)
                            ctx.stroke()
                        }
                        if (window.points.length < 2) return
                        ctx.strokeStyle = window.accent
                        ctx.lineWidth = 2
                        ctx.beginPath()
                        for (let j = 0; j < window.points.length; j++) {
                            let p = window.points[j]
                            let x = 3 + p.x * (width - 6)
                            let y = 4 + (1 - p.y) * (height - 8)
                            if (j === 0) ctx.moveTo(x, y)
                            else ctx.lineTo(x, y)
                        }
                        ctx.stroke()
                    }
                }
                Label { id: chartSource; color: window.muted; textFormat: Text.PlainText }
                Pane {
                    Layout.fillWidth: true
                    padding: 14
                    background: Rectangle { color: window.panel; radius: theme.radius }
                    contentItem: ColumnLayout {
                        RowLayout {
                            Layout.fillWidth: true
                            Label {
                                Layout.fillWidth: true
                                text: backend.thoughtTitle
                                color: window.ink
                                font.weight: Font.DemiBold
                                font.pixelSize: 16
                                wrapMode: Text.WordWrap
                            }
                            ToolButton { text: qsTr("Another thought"); onClicked: backend.nextThought() }
                        }
                        Label {
                            Layout.fillWidth: true
                            text: backend.thoughtBody
                            color: window.muted
                            wrapMode: Text.WordWrap
                        }
                    }
                }
            }
        }
    }
}
