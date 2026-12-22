import QtQuick
import Quickshell.Io
import qs.Commons
import qs.Ui

BarWidget {
  id: root

  moduleName: "demolabskr.ram"
  implicitWidth: button.implicitWidth
  implicitHeight: button.implicitHeight

  property var memory: null

  function updateMemory(content) {
    const totalMatch = /^MemTotal:[ \t]+(\d+) kB$/m.exec(content)
    const availableMatch = /^MemAvailable:[ \t]+(\d+) kB$/m.exec(content)
    const total = totalMatch ? Number(totalMatch[1]) : 0
    const available = availableMatch ? Number(availableMatch[1]) : -1

    memory = total > 0 && available >= 0 && available <= total
      ? { total: total, used: total - available }
      : null
  }

  Translations {
    id: strings
    directory: Qt.resolvedUrl("i18n")
  }

  FileView {
    id: meminfo
    path: "/proc/meminfo"
    printErrors: false
    onLoaded: root.updateMemory(text())
    onLoadFailed: root.memory = null
  }

  Timer {
    interval: 3000
    running: root.visible
    repeat: true
    onTriggered: meminfo.reload()
  }

  WidgetButton {
    id: button
    anchors.fill: parent
    bar: root.bar
    horizontalMargin: 5
    pressable: false
    pressFeedbackButtons: Qt.NoButton
    text: root.memory
      ? strings.t("label").arg(I18n.formatNumber(100 * root.memory.used / root.memory.total, 0))
      : strings.t("empty")
    tooltipText: root.memory
      ? strings.t("tooltip")
        .arg(I18n.formatNumber(root.memory.used / 1048576, 1))
        .arg(I18n.formatNumber(root.memory.total / 1048576, 1))
      : strings.t("unavailable")
  }
}
