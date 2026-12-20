import QtQuick
import qs.Commons
import qs.Commons as Commons

// The detail card: one section per service, each limit window as a meter
// with the share left and the time until it resets. Reads everything from
// the bar widget that owns it.
Column {
  id: card

  required property var widget
  required property var catalog

  component CardText: Text {
    textFormat: Text.PlainText
    color: Commons.Color.popups.text
    font.family: Style.font.family
    font.pixelSize: Style.font.body
    elide: Text.ElideRight
  }

  spacing: Style.space(14)

  Repeater {
    model: card.widget.services

    Column {
      id: section
      required property var modelData
      width: card.width
      spacing: Style.space(6)

      Item {
        width: parent.width
        height: title.implicitHeight

        CardText {
          id: title
          anchors.left: parent.left
          width: parent.width - plan.implicitWidth - Style.space(8)
          text: section.modelData.name
          font.pixelSize: Style.font.subtitle
          font.bold: true
        }
        CardText {
          id: plan
          anchors.right: parent.right
          anchors.verticalCenter: title.verticalCenter
          text: section.modelData.plan + (section.modelData.stale ? (section.modelData.plan ? " · " : "") + card.catalog.t("stale") : "")
          opacity: 0.6
          font.pixelSize: Style.font.bodySmall
        }
      }

      Repeater {
        model: section.modelData.windows

        Row {
          id: windowRow
          required property var modelData
          width: section.width
          spacing: Style.space(8)

          CardText {
            anchors.verticalCenter: parent.verticalCenter
            width: Style.space(78)
            text: windowRow.modelData.label
            opacity: 0.75
          }
          Rectangle {
            anchors.verticalCenter: parent.verticalCenter
            width: windowRow.width - Style.space(78) - Style.space(40) - Style.space(70) - Style.space(8) * 3
            height: Math.max(4, Style.space(7))
            radius: height / 2
            color: Util.alpha(Commons.Color.popups.text, 0.15)

            Rectangle {
              width: Math.max(windowRow.modelData.left > 0 ? parent.height : 0, parent.width * windowRow.modelData.left / 100)
              height: parent.height
              radius: parent.radius
              color: card.widget.levelColor(windowRow.modelData.left, Commons.Color.accent)
            }
          }
          CardText {
            anchors.verticalCenter: parent.verticalCenter
            width: Style.space(40)
            horizontalAlignment: Text.AlignRight
            text: card.widget.percentText(windowRow.modelData.left)
            color: card.widget.levelColor(windowRow.modelData.left, Commons.Color.popups.text)
          }
          CardText {
            anchors.verticalCenter: parent.verticalCenter
            width: Style.space(70)
            horizontalAlignment: Text.AlignRight
            text: card.widget.untilText(windowRow.modelData.resetMs, card.widget.nowMs)
            opacity: 0.6
          }
        }
      }

      CardText {
        visible: section.modelData.windows.length === 0
        width: section.width
        wrapMode: Text.Wrap
        elide: Text.ElideNone
        opacity: section.modelData.needsAuth ? 1 : 0.75
        color: section.modelData.needsAuth ? Commons.Color.warning : Commons.Color.popups.text
        text: !section.modelData.present ? card.catalog.t("noRecord")
          : section.modelData.needsAuth ? card.catalog.t("signIn") + (section.modelData.status ? ": " + section.modelData.status : "")
          : card.widget.fmt("tokens", card.widget.compact(section.modelData.todayTokens), card.widget.compact(section.modelData.weekTokens))
      }
    }
  }

  CardText {
    width: card.width
    opacity: 0.5
    font.pixelSize: Style.font.caption
    text: card.widget.refreshing ? card.catalog.t("refreshing")
      : (card.widget.lastRefreshMs > 0
        ? card.widget.fmt("updated", new Date(card.widget.lastRefreshMs).toLocaleTimeString(Qt.locale(Commons.I18n.formatLocale), "HH:mm")) + " · "
        : "") + card.catalog.t("hint")
  }
}
