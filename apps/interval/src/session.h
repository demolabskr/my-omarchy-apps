#pragma once

#include <QObject>
#include "hyprland-lock-notify-client.h"

class QSocketNotifier;
class Backend;

class SessionObserver final : public QObject {
    Q_OBJECT
public:
    explicit SessionObserver(Backend &backend);
    ~SessionObserver() override;

private slots:
    void sleeping(bool value);
    void shuttingDown(bool value);

private:
    void initializeWayland();
    static void global(void *, wl_registry *, uint32_t, const char *, uint32_t);
    static void globalRemoved(void *, wl_registry *, uint32_t);
    static void locked(void *, hyprland_lock_notification_v1 *);
    static void unlocked(void *, hyprland_lock_notification_v1 *);

    Backend &m_backend;
    wl_display *m_display = nullptr;
    wl_registry *m_registry = nullptr;
    hyprland_lock_notification_v1 *m_lock = nullptr;
    QSocketNotifier *m_notifier = nullptr;
};
