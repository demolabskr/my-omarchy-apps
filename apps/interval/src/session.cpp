#include "session.h"
#include "backend.h"
#include <QDBusConnection>
#include <QSocketNotifier>
#include <cstring>

SessionObserver::SessionObserver(Backend &backend) : m_backend(backend) {
    auto bus = QDBusConnection::systemBus();
    const auto manager = QStringLiteral("org.freedesktop.login1.Manager");
    const auto service = QStringLiteral("org.freedesktop.login1");
    const auto object = QStringLiteral("/org/freedesktop/login1");
    bus.connect(service, object, manager, "PrepareForSleep", this, SLOT(sleeping(bool)));
    bus.connect(service, object, manager, "PrepareForShutdown", this, SLOT(shuttingDown(bool)));
    initializeWayland();
}

void SessionObserver::sleeping(bool value) { m_backend.setSleeping(value); }
void SessionObserver::shuttingDown(bool value) { if (value) m_backend.endSession(); }

void SessionObserver::initializeWayland() {
    if (!qEnvironmentVariableIsSet("WAYLAND_DISPLAY")) return;
    m_display = wl_display_connect(nullptr);
    if (!m_display) return;
    m_registry = wl_display_get_registry(m_display);
    static const wl_registry_listener listener{global, globalRemoved};
    wl_registry_add_listener(m_registry, &listener, this);
    m_notifier = new QSocketNotifier(wl_display_get_fd(m_display), QSocketNotifier::Read, this);
    connect(m_notifier, &QSocketNotifier::activated, this, [this] {
        if (wl_display_dispatch(m_display) < 0) m_notifier->setEnabled(false);
        else wl_display_flush(m_display);
    });
    wl_display_flush(m_display);
}

void SessionObserver::global(void *data, wl_registry *registry, uint32_t name, const char *interface, uint32_t) {
    auto *self = static_cast<SessionObserver *>(data);
    if (self->m_lock || std::strcmp(interface, hyprland_lock_notifier_v1_interface.name) != 0) return;
    auto *manager = static_cast<hyprland_lock_notifier_v1 *>(
        wl_registry_bind(registry, name, &hyprland_lock_notifier_v1_interface, 1));
    self->m_lock = hyprland_lock_notifier_v1_get_lock_notification(manager);
    static const hyprland_lock_notification_v1_listener listener{locked, unlocked};
    hyprland_lock_notification_v1_add_listener(self->m_lock, &listener, self);
    hyprland_lock_notifier_v1_destroy(manager);
}

void SessionObserver::globalRemoved(void *, wl_registry *, uint32_t) {}
void SessionObserver::locked(void *data, hyprland_lock_notification_v1 *) { static_cast<SessionObserver *>(data)->m_backend.setLocked(true); }
void SessionObserver::unlocked(void *data, hyprland_lock_notification_v1 *) { static_cast<SessionObserver *>(data)->m_backend.setLocked(false); }

SessionObserver::~SessionObserver() {
    if (m_notifier) m_notifier->setEnabled(false);
    if (m_lock) hyprland_lock_notification_v1_destroy(m_lock);
    if (m_registry) wl_registry_destroy(m_registry);
    if (m_display) wl_display_disconnect(m_display);
}
