#pragma once

#include <QObject>
#include <QPointer>
#include <QSystemTrayIcon>
#include <memory>

class Backend;
class Theme;
class Translator;
class QQmlEngine;
class QQuickWindow;
class QScreen;
class QMenu;

class Controller final : public QObject {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "io.github.my3rdstory.Interval")
public:
    Controller(Backend &backend, Theme &theme, Translator &translator, bool preview);
    ~Controller() override;
    QQuickWindow *previewBreak();

public slots:
    void show();
    void dashboard();
    void rest();
    void restart();
    void snooze();
    void pause();
    void quit();

private:
    QQuickWindow *create(const QString &name);
    void showRest();
    void closeRest();
    void updateTray();
    void updateMenu();
    void addRestWindow(QScreen *screen, bool keyboard);

    Backend &m_backend;
    Theme &m_theme;
    Translator &m_translator;
    bool m_preview;
    std::unique_ptr<QQmlEngine> m_engine;
    std::unique_ptr<QMenu> m_menu;
    QSystemTrayIcon m_tray;
    QPointer<QQuickWindow> m_settings, m_dashboard;
    QList<QPointer<QQuickWindow>> m_breakWindows;
};
