#include "backend.h"
#include "content.hpp"
#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QLocale>
#include <QRandomGenerator>
#include <QSaveFile>
#include <QStandardPaths>
#include <QtGlobal>

using namespace interval;

namespace {
QString autostartPath() {
    return QStandardPaths::writableLocation(QStandardPaths::ConfigLocation) + "/autostart/interval.desktop";
}

qint64 midnight(const QDate &day) {
    return day.startOfDay().toMSecsSinceEpoch();
}

QString eventLabel(const std::string &kind) {
    if (kind == "app_start") return Backend::tr("Interval started");
    if (kind == "app_exit") return Backend::tr("Interval exited");
    if (kind == "break_auto") return Backend::tr("Scheduled break");
    if (kind == "break_manual") return Backend::tr("Manual break");
    if (kind == "restart") return Backend::tr("Timer restarted");
    if (kind == "snooze") return Backend::tr("Snoozed for five minutes");
    if (kind == "pause") return Backend::tr("Paused");
    if (kind == "resume") return Backend::tr("Resumed");
    if (kind == "lock") return Backend::tr("Screen locked");
    if (kind == "unlock") return Backend::tr("Screen unlocked");
    if (kind == "suspend") return Backend::tr("Suspended");
    if (kind == "wake") return Backend::tr("Woke from sleep");
    if (kind == "interval") return Backend::tr("Interval changed");
    return QString::fromStdString(kind);
}
}

Backend::Backend(bool demo, bool offline, QObject *parent)
    : QObject(parent), m_demo(demo),
      m_settings(QSettings::IniFormat, QSettings::UserScope, "interval", "settings"),
      m_market(demo || offline) {
    if (!demo) {
        m_minutes = qBound(1, m_settings.value("minutes", 50).toInt(), 240);
        m_allScreens = m_settings.value("allScreens", true).toBool();
        m_themeMode = qBound(0, m_settings.value("themeMode", 0).toInt(), 2);
        m_trayMode = qBound(0, m_settings.value("trayMode", 0).toInt(), 2);
        m_historyPath = QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation) + "/activity-v1.tsv";
        loadHistory();
    }
    m_clock.start();
    m_schedule.restart(tick(), static_cast<Tick>(m_minutes) * 60000);
    m_due.setSingleShot(true);
    m_due.setTimerType(Qt::PreciseTimer);
    m_minute.setSingleShot(true);
    m_ui.setInterval(1000);
    m_heartbeat.setInterval(15000);
    m_marketTimer.setInterval(60000);
    connect(&m_due, &QTimer::timeout, this, [this] { beginRest(true); });
    connect(&m_minute, &QTimer::timeout, this, [this] { emit timerChanged(); reschedule(); });
    connect(&m_ui, &QTimer::timeout, this, &Backend::timerChanged);
    connect(&m_market, &MarketFeed::changed, this, &Backend::marketChanged);
    connect(&m_marketTimer, &QTimer::timeout, this, [this] { m_market.refresh(); });
    connect(&m_heartbeat, &QTimer::timeout, this, [this] {
        const auto &events = m_history.events();
        const auto now = QDateTime::currentMSecsSinceEpoch();
        if (!events.empty() && now - events.back().time > 45000 && !held()) {
            m_history.append(events.back().time, "interrupted", ActivityState::Unknown, m_minutes);
        }
        record("heartbeat");
    });
    if (!demo) m_heartbeat.start();
    record("app_start");
    reschedule();
}

Tick Backend::tick() const { return static_cast<Tick>(m_clock.elapsed()); }

QString Backend::duration(Tick ms) {
    const auto seconds = (ms + 999) / 1000;
    return QStringLiteral("%1:%2").arg(seconds / 60, 2, 10, QChar('0')).arg(seconds % 60, 2, 10, QChar('0'));
}

QString Backend::remaining() const { return duration(m_schedule.remaining(tick())); }
QString Backend::elapsedRest() const { return duration(m_resting ? tick() - m_restStarted : 0); }
QString Backend::restTitle() const { return QString::fromWCharArray(rests.at(m_restIndex).title); }
QString Backend::restDetail() const { return QString::fromWCharArray(rests.at(m_restIndex).detail); }
QString Backend::thoughtTitle() const { return QString::fromWCharArray(thoughts.at(m_thoughtIndex).title); }
QString Backend::thoughtBody() const { return QString::fromWCharArray(thoughts.at(m_thoughtIndex).body); }

ActivityState Backend::activity() const {
    if (m_ended) return ActivityState::Offline;
    if (m_sleeping) return ActivityState::Sleeping;
    if (m_locked) return ActivityState::Locked;
    if (m_resting) return ActivityState::Resting;
    if (m_paused) return ActivityState::Paused;
    return ActivityState::Running;
}

void Backend::loadHistory() {
    QFile file(m_historyPath);
    if (!file.exists()) return;
    if (!file.open(QIODevice::ReadOnly)) {
        m_historyError = tr("Could not read activity history.");
        return;
    }
    while (!file.atEnd()) {
        const auto line = file.readLine();
        ActivityEvent decoded;
        if (!decodeActivity(line.toStdString(), decoded)) {
            m_historyError = tr("Some activity records could not be read.");
            continue;
        }
        const auto &events = m_history.events();
        if (!events.empty() && decoded.time - events.back().time > 45000
            && events.back().state != ActivityState::Offline && events.back().state != ActivityState::Sleeping
            && events.back().state != ActivityState::Locked) {
            m_history.append(events.back().time, "interrupted", ActivityState::Unknown, m_minutes);
        }
        if (!m_history.restore(decoded)) m_historyError = tr("Some activity records could not be read.");
    }
    const auto &events = m_history.events();
    if (!events.empty() && events.back().state != ActivityState::Offline) {
        m_history.append(events.back().time, "interrupted", ActivityState::Unknown, m_minutes);
    }
}

void Backend::record(const char *kind) {
    const auto event = m_history.append(QDateTime::currentMSecsSinceEpoch(), kind, activity(), m_minutes);
    if (!m_demo) {
        QFile file(m_historyPath);
        const auto line = QByteArray::fromStdString(encodeActivity(event));
        if (!QDir().mkpath(QFileInfo(file).absolutePath()) || !file.open(QIODevice::Append)
            || file.write(line) != line.size() || !file.flush()) {
            m_historyError = tr("Could not save the activity log.");
        }
    }
    emit historyChanged();
}

void Backend::reschedule() {
    m_due.stop();
    m_minute.stop();
    if (!m_resting && !m_schedule.holding()) {
        const auto remaining = m_schedule.remaining(tick());
        m_due.start(static_cast<int>(remaining));
        if (remaining > 0) {
            const auto remainder = remaining % 60000;
            m_minute.start(static_cast<int>(remainder ? remainder : 60000));
        }
    }
    if ((m_resting || m_presenting) && !m_ui.isActive()) m_ui.start();
    if (!m_resting && !m_presenting) m_ui.stop();
}

void Backend::updateHold() {
    if (held() || m_paused || m_resting) m_schedule.hold(tick());
    else m_schedule.resume(tick());
    reschedule();
    emit timerChanged();
}

void Backend::setLocked(bool value) {
    if (m_locked == value) return;
    m_locked = value;
    if (value && m_resting) {
        finishRest();
        m_schedule.restart(tick(), static_cast<Tick>(m_minutes) * 60000);
        m_schedule.hold(tick());
    }
    updateHold();
    record(value ? "lock" : "unlock");
}

void Backend::setSleeping(bool value) {
    if (m_sleeping == value) return;
    m_sleeping = value;
    if (value && m_resting) {
        finishRest();
        m_schedule.restart(tick(), static_cast<Tick>(m_minutes) * 60000);
        m_schedule.hold(tick());
    }
    updateHold();
    record(value ? "suspend" : "wake");
}

void Backend::beginRest(bool automatic) {
    if (held() || m_resting || (automatic && m_paused)) return;
    m_resting = true;
    m_restStarted = tick();
    const auto restCount = static_cast<int>(rests.size());
    m_restIndex = (m_restIndex + 1 + QRandomGenerator::global()->bounded(restCount - 1)) % restCount;
    nextThought();
    updateHold();
    record(automatic ? "break_auto" : "break_manual");
    m_market.refresh();
    m_marketTimer.start();
    emit restOpened();
}

void Backend::finishRest() {
    if (!m_resting) return;
    m_resting = false;
    m_marketTimer.stop();
    emit restClosed();
}

void Backend::restart() {
    finishRest();
    m_paused = false;
    m_schedule.restart(tick(), static_cast<Tick>(m_minutes) * 60000);
    updateHold();
    record("restart");
}

void Backend::snooze() {
    finishRest();
    m_paused = false;
    m_schedule.restart(tick(), 5 * 60000);
    updateHold();
    record("snooze");
}

void Backend::togglePause() {
    if (m_resting) return;
    m_paused = !m_paused;
    updateHold();
    record(m_paused ? "pause" : "resume");
}

void Backend::nextThought() {
    const auto count = static_cast<int>(thoughts.size());
    m_thoughtIndex = (m_thoughtIndex + 1 + QRandomGenerator::global()->bounded(count - 1)) % count;
    emit thoughtChanged();
}

void Backend::refreshMarket() { if (m_resting) m_market.refresh(true); }
void Backend::setPresenting(bool visible) { m_presenting = visible; reschedule(); }
void Backend::endSession() { if (!m_ended) { m_ended = true; record("app_exit"); } }

void Backend::changeMinutes(int value) {
    if (value < 1 || value > 240 || value == m_minutes) return;
    m_minutes = value;
    if (!m_demo) m_settings.setValue("minutes", value);
    if (!m_resting) {
        m_schedule.restart(tick(), static_cast<Tick>(value) * 60000);
        updateHold();
    }
    record("interval");
    emit preferencesChanged();
}

void Backend::changeAllScreens(bool enabled) {
    if (m_allScreens == enabled) return;
    m_allScreens = enabled;
    if (!m_demo) m_settings.setValue("allScreens", enabled);
    emit preferencesChanged();
}

void Backend::changeThemeMode(int mode) {
    if (mode < 0 || mode > 2 || mode == m_themeMode) return;
    m_themeMode = mode;
    if (!m_demo) m_settings.setValue("themeMode", mode);
    emit preferencesChanged();
}

void Backend::changeTrayMode(int mode) {
    if (mode < 0 || mode > 2 || mode == m_trayMode) return;
    m_trayMode = mode;
    if (!m_demo) m_settings.setValue("trayMode", mode);
    emit preferencesChanged();
}

bool Backend::autostart() const { return !m_demo && QFile::exists(autostartPath()); }

void Backend::changeAutostart(bool enabled) {
    if (m_demo || enabled == autostart()) return;
    bool saved = false;
    if (enabled) {
        QSaveFile file(autostartPath());
        if (QDir().mkpath(QFileInfo(file).absolutePath()) && file.open(QIODevice::WriteOnly)) {
            QString program = QCoreApplication::applicationFilePath();
            program.replace("\\", "\\\\").replace("\"", "\\\"").replace("$", "\\$").replace("%", "%%");
            const auto contents = QStringLiteral("[Desktop Entry]\nType=Application\nName=Interval\nExec=\"%1\" --background\nTerminal=false\nIcon=interval\n").arg(program).toUtf8();
            saved = file.write(contents) == contents.size() && file.commit();
        }
    } else {
        saved = QFile::remove(autostartPath());
    }
    m_settingsError = saved ? QString() : tr("Could not change login startup.");
    emit preferencesChanged();
}

CountdownIndicator Backend::indicator() const {
    return countdownIndicator(m_schedule.remaining(tick()), m_schedule.holding(), m_resting,
                               static_cast<TaskbarMode>(m_trayMode));
}

QString Backend::selectedDate() const { return QLocale().toString(m_day, QLocale::LongFormat); }
bool Backend::canSeeNextDay() const { return m_day < QDate::currentDate(); }
void Backend::changeDay(int steps) {
    m_day = std::min(m_day.addDays(qBound(-1, steps, 1)), QDate::currentDate());
    emit historyChanged();
}
void Backend::today() { m_day = QDate::currentDate(); emit historyChanged(); }

QVariantList Backend::dayBars() const {
    const auto begin = midnight(m_day);
    const auto end = midnight(m_day.addDays(1));
    QVariantList list;
    for (const auto &span : m_history.spans(begin, end, QDateTime::currentMSecsSinceEpoch())) {
        list.push_back(QVariantMap{{"start", (span.begin - begin) / double(end - begin)},
                                  {"length", (span.end - span.begin) / double(end - begin)},
                                  {"state", static_cast<int>(span.state)}});
    }
    return list;
}

QVariantList Backend::totals() const {
    const auto total = m_history.summarize(midnight(m_day), midnight(m_day.addDays(1)), QDateTime::currentMSecsSinceEpoch());
    QVariantList result;
    for (const auto ms : total.milliseconds) result.push_back(ms / 60000.0);
    return result;
}

QVariantList Backend::week() const {
    QVariantList list;
    const auto now = QDateTime::currentMSecsSinceEpoch();
    for (int step = -6; step <= 0; ++step) {
        const auto date = m_day.addDays(step);
        const auto total = m_history.summarize(midnight(date), midnight(date.addDays(1)), now);
        QVariantList values;
        for (const auto ms : total.milliseconds) values.push_back(ms / 60000.0);
        list.push_back(QVariantMap{{"day", QLocale().toString(date, "M/d")}, {"minutes", values},
                                   {"rests", total.rests}, {"restarts", total.restarts}});
    }
    return list;
}

QVariantList Backend::dayEvents() const {
    QVariantList list;
    const auto begin = midnight(m_day), end = midnight(m_day.addDays(1));
    const auto &events = m_history.events();
    for (auto it = events.rbegin(); it != events.rend(); ++it) {
        if (it->time < begin) break;
        if (it->time >= end || it->kind == "heartbeat") continue;
        list.push_back(QVariantMap{{"time", QDateTime::fromMSecsSinceEpoch(it->time).toString("HH:mm")},
                                   {"event", eventLabel(it->kind)}, {"state", static_cast<int>(it->state)}});
    }
    return list;
}
