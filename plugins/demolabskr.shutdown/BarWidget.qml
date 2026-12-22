import QtQuick
import qs.Commons
import qs.Ui

BarWidget {
  id: root
  moduleName: "demolabskr.shutdown"
  implicitWidth: button.implicitWidth
  implicitHeight: button.implicitHeight

  Translations { id: strings; directory: Qt.resolvedUrl("i18n") }

  WidgetButton {
    id: button
    anchors.fill: parent
    bar: root.bar
    text: "󰐥"
    tooltipText: strings.t("shutdown")
    onPressed: function(mouseButton) {
      if (mouseButton === Qt.LeftButton) root.bar.run("if command -v encore >/dev/null; then timeout 20 encore prepare-exit; fi; omarchy system shutdown")
    }
  }
}
