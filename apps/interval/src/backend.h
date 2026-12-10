#pragma once

#include "activity.hpp"
#include "core.hpp"
#include "market.h"
#include <QDate>
#include <QElapsedTimer>
#include <QObject>
#include <QSettings>
#include <QTimer>
#include <QVariantList>

class Backend : public QObject {
    Q_OBJECT
    Q_PROPERTY(int minutes READ minutes WRITE changeMinutes NOTIFY preferencesChanged)
    Q_PROPERTY(bool allScreens READ allScreens WRITE changeAllScreens NOTIFY preferencesChanged)
    Q_PROPERTY(int themeMode READ themeMode WRITE changeThemeMode NOTIFY preferencesChanged)
    Q_PROPERTY(int trayMode READ trayMode WRITE changeTrayMode NOTIFY preferencesChanged)
    Q_PROPERTY(bool autostart READ autostart WRITE changeAutostart NOTIFY preferencesChanged)
    Q_PROPERTY(bool paused READ paused NOTIFY timerChanged)
    Q_PROPERTY(bool resting READ resting NOTIFY timerChanged)
    Q_PROPERTY(bool held READ held NOTIFY timerChanged)
    Q_PROPERTY(QString remaining READ remaining NOTIFY timerChanged)
    Q_PROPERTY(QString elapsedRest READ elapsedRest NOTIFY timerChanged)
    Q_PROPERTY(QString restTitle READ restTitle NOTIFY timerChanged)
    Q_PROPERTY(QString restDetail READ restDetail NOTIFY timerChanged)
    Q_PROPERTY(QString thoughtTitle READ thoughtTitle NOTIFY thoughtChanged)
    Q_PROPERTY(QString thoughtBody READ thoughtBody NOTIFY thoughtChanged)
    Q_PROPERTY(QString usd READ usd NOTIFY marketChanged)
    Q_PROPERTY(QString won READ won NOTIFY marketChanged)
    Q_PROPERTY(QString usdSource READ usdSource NOTIFY marketChanged)
    Q_PROPERTY(QString wonSource READ wonSource NOTIFY marketChanged)
    Q_PROPERTY(QString historyError READ historyError NOTIFY historyChanged)
    Q_PROPERTY(QString selectedDate READ selectedDate NOTIFY historyChanged)
    Q_PROPERTY(QVariantList dayBars READ dayBars NOTIFY historyChanged)
    Q_PROPERTY(QVariantList totals READ totals NOTIFY historyChanged)
    Q_PROPERTY(QVariantList week READ week NOTIFY historyChanged)
    Q_PROPERTY(QVariantList dayEvents READ dayEvents NOTIFY historyChanged)
    Q_PROPERTY(bool canSeeNextDay READ canSeeNextDay NOTIFY historyChanged)
    Q_PROPERTY(QString settingsError READ settingsError NOTIFY preferencesChanged)

public:
    explicit Backend(bool demo = false, bool offline = false, QObject *parent = nullptr);
    int minutes() const { return m_minutes; }
    bool allScreens() const { return m_allScreens; }
    int themeMode() const { return m_themeMode; }
    int trayMode() const { return m_trayMode; }
    bool autostart() const;
    bool paused() const { return m_paused; }
    bool resting() const { return m_resting; }
    bool held() const { return m_locked || m_sleeping; }
    QString remaining() const;
    QString elapsedRest() const;
    QString restTitle() const;
    QString restDetail() const;
    QString thoughtTitle() const;
    QString thoughtBody() const;
    QString usd() const { return m_market.price(false); }
    QString won() const { return m_market.price(true); }
    QString usdSource() const { return m_market.priceSource(false); }
    QString wonSource() const { return m_market.priceSource(true); }
    QString historyError() const { return m_historyError; }
    QString settingsError() const { return m_settingsError; }
    QString selectedDate() const;
    bool canSeeNextDay() const;
    QVariantList dayBars() const;
    QVariantList totals() const;
    QVariantList week() const;
    QVariantList dayEvents() const;
    interval::CountdownIndicator indicator() const;

    void changeMinutes(int value);
    void changeAllScreens(bool enabled);
    void changeThemeMode(int mode);
    void changeTrayMode(int mode);
    void changeAutostart(bool enabled);

    Q_INVOKABLE void beginRest(bool automatic = false);
    Q_INVOKABLE void restart();
    Q_INVOKABLE void snooze();
    Q_INVOKABLE void togglePause();
    Q_INVOKABLE void nextThought();
    Q_INVOKABLE void refreshMarket();
    Q_INVOKABLE QVariantList marketChart(bool won) const { return m_market.chart(won); }
    Q_INVOKABLE QString chartSource(bool won) const { return m_market.chartSource(won); }
    Q_INVOKABLE void changeDay(int steps);
    Q_INVOKABLE void today();
    void setPresenting(bool visible);
    void endSession();
    void setLocked(bool value);
    void setSleeping(bool value);

signals:
    void preferencesChanged();
    void timerChanged();
    void thoughtChanged();
    void marketChanged();
    void historyChanged();
    void restOpened();
    void restClosed();

private:
    interval::Tick tick() const;
    interval::ActivityState activity() const;
    void reschedule();
    void finishRest();
    void updateHold();
    void record(const char *kind);
    void loadHistory();
    static QString duration(interval::Tick milliseconds);

    bool m_demo = false;
    QSettings m_settings;
    QElapsedTimer m_clock;
    interval::Schedule m_schedule;
    interval::ActivityHistory m_history;
    MarketFeed m_market;
    QTimer m_due, m_minute, m_ui, m_heartbeat, m_marketTimer;
    QDate m_day = QDate::currentDate();
    QString m_historyPath, m_historyError, m_settingsError;
    interval::Tick m_restStarted = 0;
    int m_minutes = 50, m_themeMode = 0, m_trayMode = 0;
    int m_restIndex = 0, m_thoughtIndex = 0;
    bool m_allScreens = true, m_resting = false, m_paused = false;
    bool m_locked = false, m_sleeping = false, m_presenting = false, m_ended = false;
};
