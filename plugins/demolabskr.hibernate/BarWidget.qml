import QtQuick
import qs.Commons
import qs.Ui

BarWidget {
  id: root
  moduleName: "demolabskr.hibernate"
  implicitWidth: button.implicitWidth
  implicitHeight: button.implicitHeight

  Translations { id: strings; directory: Qt.resolvedUrl("i18n") }

  WidgetButton {
    id: button
    anchors.fill: parent
    bar: root.bar
    text: "󰤁"
    tooltipText: strings.t("hibernate")
    onPressed: function(mouseButton) {
      if (mouseButton === Qt.LeftButton) root.bar.run("systemctl hibernate")
    }
  }
}
