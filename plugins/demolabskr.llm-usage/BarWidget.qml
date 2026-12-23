import QtQuick
import Quickshell
import Quickshell.Io
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// GPT (Codex), Claude, and OpenCode usage straight in the bar.
//
// The numbers come from the records Omarchy's own collectors write to
// ~/.local/state/omarchy/agents/usage/ (omarchy-agent-usage-update). This
// widget never reads credentials or talks to the network itself; it reads
// those records and asks the collector for fresh limits on its interval.
BarWidget {
  id: root
  moduleName: "demolabskr.llm-usage"
  implicitWidth: button.implicitWidth
  implicitHeight: button.implicitHeight

  Commons.Translations { id: strings; directory: Qt.resolvedUrl("i18n") }

  readonly property string home: Quickshell.env("HOME") || ""
  readonly property string usageDir: (Quickshell.env("XDG_STATE_HOME") || home + "/.local/state") + "/omarchy/agents/usage"
  readonly property int refreshMinutes: Math.max(1, Math.min(120, Number(setting("refreshIntervalMin", 5)) || 5))

  // Shown in this order, under these names.
  readonly property var serviceIds: ["codex", "claude", "opencode"]
  readonly property var serviceNames: ({ codex: "GPT", claude: "Claude", opencode: "OpenCode" })

  property var records: ({})
  property real nowMs: Date.now()
  property real lastRefreshMs: 0
  property bool popupOpen: false
  readonly property bool refreshing: updateProcess.running || renewProcess.running

  readonly property var services: {
    var out = []
    for (var i = 0; i < serviceIds.length; i++) out.push(summarize(serviceIds[i], records[serviceIds[i]], nowMs))
    return out
  }

  function close() { popupOpen = false }

  // ---- record parsing -------------------------------------------------

  function shortLabel(label) {
    var s = String(label || "")
    if (/5-hour|\b5h\b|session|rolling/i.test(s)) return "5h"
    if (/weekly|7-day/i.test(s)) return "7d"
    if (/monthly/i.test(s)) return "30d"
    return s.length > 14 ? s.slice(0, 13) + "…" : s
  }

  function scopedLabel(entry) {
    var title = String(entry.title || entry.label || "")
    var model = title.replace(/\s*\b(session|weekly|monthly|5-hour|7-day)\b.*$/i, "").trim()
    var window = shortLabel(title.slice(model.length))
    var text = model ? model + " " + window : window
    return text.length > 14 ? text.slice(0, 13) + "…" : text
  }

  function summarize(id, record, now) {
    var s = {
      id: id,
      name: serviceNames[id] || id,
      present: !!record,
      plan: "",
      windows: [],
      worst: -1,
      stale: false,
      needsAuth: false,
      status: "",
      todayTokens: 0,
      weekTokens: 0
    }
    if (!record) return s
    s.plan = String(record.tierLabel || "").slice(0, 40)
    s.stale = record.limitsStale === true
    var limits = Array.isArray(record.limits) ? record.limits : []
    for (var i = 0; i < limits.length && i < 12; i++) {
      var entry = limits[i] || {}
      var used = Number(entry.percent)
      if (!isFinite(used) || used < 0) continue
      var resetMs = Date.parse(entry.resetsAt || "")
      if (!isFinite(resetMs)) resetMs = 0
      // A window whose reset has passed starts over.
      if (resetMs > 0 && resetMs <= now) used = 0
      var left = Math.max(0, Math.min(100, 100 - used * 100))
      var scoped = !!entry.title
      s.windows.push({ label: scoped ? scopedLabel(entry) : shortLabel(entry.label), left: left, resetMs: resetMs, scoped: scoped })
      if (!scoped && (s.worst < 0 || left < s.worst)) s.worst = left
    }
    // Only model-scoped windows: let the tightest of those speak for the bar.
    if (s.worst < 0) {
      for (var k = 0; k < s.windows.length; k++)
        if (s.worst < 0 || s.windows[k].left < s.worst) s.worst = s.windows[k].left
    }
    var help = String(record.authHelpText || "").trim()
    var status = String(record.usageStatusText || "").trim()
    s.needsAuth = s.windows.length === 0 && (help !== "" || /auth|sign/i.test(status))
    s.status = (help || status).slice(0, 160)
    s.todayTokens = Math.max(0, Number(record.todayTotalTokens) || 0)
    var days = Array.isArray(record.recentDays) ? record.recentDays : []
    for (var d = 0; d < days.length && d < 14; d++) s.weekTokens += Math.max(0, Number(days[d] && days[d].messageCount) || 0)
    return s
  }

  // A catalog string with its placeholders filled; empty until the catalog
  // has loaded, so the first binding doesn't format a bare key.
  function fmt(key) {
    var text = strings.t(key)
    if (text.indexOf("%1") < 0) return ""
    for (var i = 1; i < arguments.length; i++) text = text.arg(arguments[i])
    return text
  }

  // ---- formatting ------------------------------------------------------

  function levelColor(left, fallback) {
    if (left < 15) return Commons.Color.urgent
    if (left < 40) return Commons.Color.warning
    return fallback
  }

  function percentText(left) {
    return Commons.I18n.formatNumber(Math.floor(left)) + "%"
  }

  function compact(n) {
    var v = Number(n) || 0
    if (v >= 1e9) return Commons.I18n.formatNumber(v / 1e9, 1) + "B"
    if (v >= 1e6) return Commons.I18n.formatNumber(v / 1e6, 1) + "M"
    if (v >= 1e3) return Commons.I18n.formatNumber(v / 1e3, 1) + "K"
    return Commons.I18n.formatNumber(Math.round(v))
  }

  function untilText(resetMs, now) {
    if (!(resetMs > now)) return ""
    var mins = Math.floor((resetMs - now) / 60000)
    var d = Math.floor(mins / 1440), h = Math.floor((mins % 1440) / 60), m = mins % 60
    if (d > 0) return fmt("duration.dh", Commons.I18n.formatNumber(d), Commons.I18n.formatNumber(h))
    if (h > 0) return fmt("duration.hm", Commons.I18n.formatNumber(h), Commons.I18n.formatNumber(m))
    return fmt("duration.m", Commons.I18n.formatNumber(Math.max(1, m)))
  }

  function barValue(s) {
    if (s.worst >= 0) return percentText(s.worst)
    if (s.needsAuth) return strings.t("bar.signIn")
    if (!s.present) return "-"
    return fmt("bar.tokens", compact(s.todayTokens))
  }

  function tooltip() {
    var lines = []
    for (var i = 0; i < services.length; i++) {
      var s = services[i]
      var head = s.name + (s.plan ? " · " + s.plan : "")
      if (s.windows.length > 0) {
        var parts = []
        for (var j = 0; j < s.windows.length; j++) {
          var w = s.windows[j]
          var until = untilText(w.resetMs, nowMs)
          parts.push(w.label + " " + fmt("left", Commons.I18n.formatNumber(Math.floor(w.left))) + (until ? " (" + until + ")" : ""))
        }
        lines.push(head + ": " + parts.join(", "))
      } else if (s.needsAuth) {
        lines.push(head + ": " + strings.t("signIn"))
      } else if (!s.present) {
        lines.push(head + ": " + strings.t("noRecord"))
      } else {
        lines.push(head + ": " + fmt("tokens", compact(s.todayTokens), compact(s.weekTokens)))
      }
    }
    lines.push(strings.t("hint"))
    return lines.join("\n")
  }

  // ---- data ------------------------------------------------------------

  function setRecord(id, text) {
    var next = Object.assign({}, records)
    try {
      var parsed = JSON.parse(String(text || ""))
      next[id] = parsed && typeof parsed === "object" ? parsed : null
    } catch (e) {
      console.warn("llm-usage", "Ignoring bad usage record", id)
      next[id] = null
    }
    records = next
    nowMs = Date.now()
  }

  function clearRecord(id) {
    var next = Object.assign({}, records)
    next[id] = null
    records = next
  }

  function reloadRecords() {
    codexFile.reload()
    claudeFile.reload()
    opencodeFile.reload()
    nowMs = Date.now()
  }

  // One bar exists per monitor; only the first instance runs the collector.
  function isLeader() {
    var items = bar && typeof bar.moduleWidgets === "function" ? bar.moduleWidgets(moduleName) : []
    return items.length === 0 || items[0] === root
  }

  function refresh(force) {
    nowMs = Date.now()
    if (!force && !isLeader()) return
    runUpdate(serviceIds)
  }

  function runUpdate(ids) {
    if (updateProcess.running || renewProcess.running) return
    updateProcess.command = ["omarchy-agent-usage-update", "--limits-only"].concat(ids)
    updateProcess.running = true
  }

  // Claude Code's saved access token lives about eight hours and only the CLI
  // renews it. When it's used through another app, the token lapses and the
  // collector keeps showing the last limits it saw. `claude -p /usage` is a
  // local command: it makes no model request, costs nothing, and renews the
  // token on the way, after which the collector can read live limits again.
  readonly property int renewRetryMs: 30 * 60000
  property real lastRenewMs: 0

  function claudeTokenLapsed(record) {
    if (!record || record.limitsStale !== true) return false
    return /limits paused/i.test(String(record.usageStatusText || ""))
      || /access token has lapsed/i.test(String(record.authHelpText || ""))
  }

  function maybeRenewClaude() {
    if (!claudeTokenLapsed(records.claude) || !isLeader()) return
    if (renewProcess.running || updateProcess.running) return
    if (Date.now() - lastRenewMs < renewRetryMs) return
    lastRenewMs = Date.now()
    renewProcess.running = true
  }

  FileView {
    id: codexFile
    path: root.usageDir + "/codex.json"
    watchChanges: true
    printErrors: false
    onFileChanged: reload()
    onLoaded: root.setRecord("codex", text())
    onLoadFailed: root.clearRecord("codex")
  }
  FileView {
    id: claudeFile
    path: root.usageDir + "/claude.json"
    watchChanges: true
    printErrors: false
    onFileChanged: reload()
    onLoaded: {
      root.setRecord("claude", text())
      root.maybeRenewClaude()
    }
    onLoadFailed: root.clearRecord("claude")
  }
  FileView {
    id: opencodeFile
    path: root.usageDir + "/opencode.json"
    watchChanges: true
    printErrors: false
    onFileChanged: reload()
    onLoaded: root.setRecord("opencode", text())
    onLoadFailed: root.clearRecord("opencode")
  }

  Process {
    id: updateProcess
    running: false
    onExited: {
      root.lastRefreshMs = Date.now()
      // The collector replaces records with an atomic mv; reload in case the
      // file watch didn't rearm on the new inode.
      root.broadcast("reloadRecords")
    }
    stderr: StdioCollector {
      waitForEnd: true
      onStreamFinished: if (text.trim() !== "") console.warn("llm-usage", text.trim().slice(0, 400))
    }
  }

  Process {
    id: renewProcess
    running: false
    workingDirectory: root.home + "/.local/state"
    command: ["timeout", "90", "claude", "-p", "/usage", "--no-session-persistence", "--strict-mcp-config"]
    stdout: StdioCollector { waitForEnd: true }
    onExited: function(exitCode) {
      if (exitCode !== 0) console.warn("llm-usage", "claude -p /usage exited with " + exitCode)
      root.runUpdate(["claude"])
    }
  }

  Timer {
    interval: root.refreshMinutes * 60000
    running: true
    repeat: true
    triggeredOnStart: true
    onTriggered: root.refresh(false)
  }

  // Countdowns in the card tick only while it is open.
  Timer {
    interval: 30000
    running: root.popupOpen
    repeat: true
    onTriggered: root.nowMs = Date.now()
  }

  // ---- bar -------------------------------------------------------------

  readonly property real meterWidth: Style.space(22)
  readonly property real meterHeight: Math.max(3, Style.space(4))
  readonly property color barText: bar ? bar.barForeground : Commons.Color.bar.text

  WidgetButton {
    id: button
    anchors.fill: parent
    bar: root.bar
    text: ""
    labelVisible: false
    hasVisualContent: true
    fixedWidth: root.vertical ? -1 : content.implicitWidth + scaledHorizontalMargin * 2
    fixedHeight: root.vertical ? content.implicitHeight + scaledVerticalPadding * 2 : -1
    tooltipText: root.tooltip()
    onPressed: function(mouseButton) {
      if (mouseButton === Qt.RightButton) {
        root.refresh(true)
      } else if (mouseButton === Qt.LeftButton) {
        root.popupOpen = !root.popupOpen
        if (root.popupOpen) root.refresh(true)
      }
    }
  }

  Grid {
    id: content
    anchors.centerIn: parent
    columns: root.vertical ? 1 : root.services.length
    columnSpacing: Style.space(10)
    rowSpacing: Style.space(4)
    scale: button.pressScale

    Repeater {
      model: root.services

      Row {
        id: segment
        required property var modelData
        spacing: Style.space(4)
        opacity: modelData.stale ? 0.6 : 1

        Text {
          anchors.verticalCenter: parent.verticalCenter
          textFormat: Text.PlainText
          text: root.vertical ? segment.modelData.name.slice(0, 1) : segment.modelData.name
          color: root.barText
          opacity: 0.7
          font.family: root.bar ? root.bar.fontFamily : Style.font.family
          font.pixelSize: Style.font.bodySmall
          renderType: Text.NativeRendering
        }

        Rectangle {
          visible: !root.vertical && segment.modelData.worst >= 0
          anchors.verticalCenter: parent.verticalCenter
          width: root.meterWidth
          height: root.meterHeight
          radius: height / 2
          color: Util.alpha(root.barText, 0.22)

          Rectangle {
            width: Math.max(segment.modelData.worst > 0 ? parent.height : 0, parent.width * segment.modelData.worst / 100)
            height: parent.height
            radius: parent.radius
            color: root.levelColor(segment.modelData.worst, Commons.Color.accent)
          }
        }

        Text {
          anchors.verticalCenter: parent.verticalCenter
          textFormat: Text.PlainText
          text: root.barValue(segment.modelData)
          color: segment.modelData.worst >= 0
            ? root.levelColor(segment.modelData.worst, root.barText)
            : (segment.modelData.needsAuth ? Commons.Color.warning : root.barText)
          font.family: root.bar ? root.bar.fontFamily : Style.font.family
          font.pixelSize: Style.font.body
          renderType: Text.NativeRendering
        }
      }
    }
  }

  // ---- detail card -----------------------------------------------------

  PopupCard {
    id: popup
    anchorItem: root
    bar: root.bar
    owner: root
    open: root.popupOpen
    contentWidth: popup.fittedContentWidth(Style.space(330))
    contentHeight: popup.fittedContentHeight(card.implicitHeight)

    UsageCard {
      id: card
      width: parent.width
      widget: root
      catalog: strings
    }
  }
}
