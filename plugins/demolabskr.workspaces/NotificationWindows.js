// Match a sender to its most recently focused window. Prefer the sender PID
// and a desktop ID over a display name, which is often localized.
function normalize(value) {
  return String(value || "").toLowerCase().trim().replace(/\.desktop$/, "")
}

function words(value) {
  return value.split(/[^a-z0-9]+/).filter(function(word) { return word.length > 0 })
}

function senderScore(row, window) {
  var pid = Number(row.senderPid)
  if (pid > 0 && Number(window.pid) === pid) return 4

  var source = normalize(row.source)
  var icon = normalize(row.appIcon)
  var app = normalize(row.app).replace(/\s+desktop$/, "")
  var classes = [normalize(window["class"]), normalize(window.initialClass)]
  var score = 0
  for (var i = 0; i < classes.length; i++) {
    var name = classes[i]
    if (!name) continue
    if (icon && name === icon) score = Math.max(score, 3)
    if (source && (name === source || name.indexOf("chrome-" + source + "__") === 0))
      score = Math.max(score, 3)
    if (app.length < 4) continue
    if (name === app) score = Math.max(score, 2)
    var appParts = words(app)
    var classParts = words(name)
    var suffix = classParts.slice(-appParts.length).join(".")
    if (appParts.length && suffix === appParts.join("."))
      score = Math.max(score, 2)
    if (appParts.length === 1 && classParts.indexOf(appParts[0]) !== -1)
      score = Math.max(score, 1)
  }
  return score
}

function workspaceFor(row, windows) {
  var best = null
  var bestScore = 0
  var bestFocus = Infinity
  for (var i = 0; i < windows.length; i++) {
    var window = windows[i]
    if (!window || !window.workspace) continue
    var id = Number(window.workspace.id)
    var name = String(window.workspace.name || "")
    if (!Number.isInteger(id) || id === 0 || name.indexOf("special:") === 0) continue
    var score = senderScore(row, window)
    if (!score) continue
    var focus = window.focusHistoryID === undefined ? Infinity : Number(window.focusHistoryID)
    if (score > bestScore || (score === bestScore && focus < bestFocus)) {
      best = id
      bestScore = score
      bestFocus = focus
    }
  }
  return best
}
