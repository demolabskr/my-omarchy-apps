#include "controller.h"
#include "backend.h"
#include "theme.h"
#include "translator.h"
#include <LayerShellQt/Window>
#include <QApplication>
#include <QCursor>
#include <QIcon>
#include <QMenu>
#include <QPainter>
#include <QQmlComponent>
#include <QQmlContext>
#include <QQmlEngine>
#include <QQuickWindow>
#include <QScreen>
#include <utility>

Controller::Controller(Backend &backend, Theme &theme, Translator &translator, bool preview)
    : m_backend(backend), m_theme(theme), m_translator(translator), m_preview(preview) {
    connect(&backend, &Backend::restOpened, this, &Controller::showRest);
    connect(&backend, &Backend::restClosed, this, &Controller::closeRest);
    connect(&backend, &Backend::timerChanged, this, &Controller::updateTray);
    connect(&backend, &Backend::preferencesChanged, this, &Controller::updateTray);
    connect(&theme, &Theme::changed, this, &Controller::updateTray);
    connect(&translator, &Translator::changed, this, [this] {
        if (m_engine) m_engine->retranslate();
        updateTray();
    });
    connect(qApp, &QGuiApplication::screenAdded, this, [this](QScreen *screen) {
        if (!m_preview && m_backend.resting() && m_backend.allScreens()) addRestWindow(screen, false);
    });
    connect(qApp, &QGuiApplication::screenRemoved, this, [this](QScreen *) {
        if (!m_preview && m_backend.resting()) showRest();
    });

    if (!preview) {
        m_menu = std::make_unique<QMenu>();
        m_tray.setContextMenu(m_menu.get());
        connect(m_menu.get(), &QMenu::aboutToShow, this, &Controller::updateMenu);
        connect(&m_tray, &QSystemTrayIcon::activated, this, [this](auto reason) {
            if (reason == QSystemTrayIcon::Trigger || reason == QSystemTrayIcon::DoubleClick) show();
        });
        updateTray();
        m_tray.show();
    }
}

Controller::~Controller() {
    m_tray.hide();
    qDeleteAll(m_breakWindows);
    delete m_dashboard;
    delete m_settings;
}

QQuickWindow *Controller::create(const QString &name) {
    if (!m_engine) {
        m_engine = std::make_unique<QQmlEngine>();
        m_engine->rootContext()->setContextProperty("theme", &m_theme);
        m_engine->rootContext()->setContextProperty("translator", &m_translator);
        m_engine->rootContext()->setContextProperty("backend", &m_backend);
        m_engine->rootContext()->setContextProperty("controller", this);
    }
    QQmlComponent component(m_engine.get(), QUrl("qrc:/" + name + ".qml"));
    auto *object = component.create();
    if (auto *window = qobject_cast<QQuickWindow *>(object)) return window;
    delete object;
    qWarning() << component.errorString();
    return nullptr;
}

void Controller::show() {
    if (!m_settings) {
        m_settings = create("Main");
        if (!m_settings) return;
        connect(m_settings, &QQuickWindow::visibleChanged, this,
                [this](bool visible) { m_backend.setPresenting(visible); });
    }
    m_settings->show();
    m_settings->raise();
    m_settings->requestActivate();
}

void Controller::dashboard() {
    if (!m_dashboard) m_dashboard = create("Dashboard");
    if (!m_dashboard) return;
    m_dashboard->show();
    m_dashboard->raise();
    m_dashboard->requestActivate();
}

void Controller::rest() { m_backend.beginRest(); }
void Controller::restart() { m_backend.restart(); }
void Controller::snooze() { m_backend.snooze(); }
void Controller::pause() { m_backend.togglePause(); }
void Controller::quit() { QCoreApplication::quit(); }

void Controller::addRestWindow(QScreen *screen, bool keyboard) {
    auto *window = create("Break");
    if (!window) return;
    m_breakWindows.push_back(window);
    window->setScreen(screen);
    if (QGuiApplication::platformName().startsWith("wayland")) {
        auto *layer = LayerShellQt::Window::get(window);
        using L = LayerShellQt::Window;
        layer->setScope("interval-break");
        layer->setLayer(L::LayerOverlay);
        layer->setAnchors(L::Anchors(L::AnchorTop) | L::AnchorRight | L::AnchorBottom | L::AnchorLeft);
        layer->setExclusiveZone(-1);
        layer->setScreen(screen);
        layer->setKeyboardInteractivity(keyboard ? L::KeyboardInteractivityExclusive : L::KeyboardInteractivityOnDemand);
        window->show();
    } else {
        window->showFullScreen();
    }
}

void Controller::showRest() {
    closeRest();
    if (m_preview) {
        if (auto *window = create("Break")) {
            m_breakWindows.push_back(window);
            window->show();
        }
        return;
    }
    auto *focused = QGuiApplication::screenAt(QCursor::pos());
    if (!focused) focused = QGuiApplication::primaryScreen();
    if (!focused) return;
    if (m_settings) m_settings->hide();
    addRestWindow(focused, true);
    if (m_backend.allScreens()) {
        for (auto *screen : QGuiApplication::screens()) {
            if (screen != focused) addRestWindow(screen, false);
        }
    }
}

void Controller::closeRest() {
    for (auto window : std::exchange(m_breakWindows, {})) {
        if (!window) continue;
        window->hide();
        window->deleteLater();
    }
}

QQuickWindow *Controller::previewBreak() {
    rest();
    return m_breakWindows.isEmpty() ? nullptr : m_breakWindows.first().data();
}

void Controller::updateMenu() {
    if (!m_menu) return;
    m_menu->clear();
    m_menu->addAction(tr("Settings"), this, &Controller::show);
    m_menu->addAction(tr("Activity"), this, &Controller::dashboard);
    m_menu->addSeparator();
    m_menu->addAction(tr("Take a break"), this, &Controller::rest);
    m_menu->addAction(tr("Restart timer"), this, &Controller::restart);
    m_menu->addAction(m_backend.paused() ? tr("Resume") : tr("Pause"), this, &Controller::pause);
    m_menu->addSeparator();
    m_menu->addAction(tr("Quit Interval"), this, &Controller::quit);
}

void Controller::updateTray() {
    if (m_preview) return;
    const auto indicator = m_backend.indicator();
    QIcon icon(":/interval.svg");
    if (indicator.visible) {
        QPixmap pixels(64, 64);
        pixels.fill(Qt::transparent);
        QPainter painter(&pixels);
        painter.setRenderHint(QPainter::Antialiasing);
        const auto fill = indicator.warning ? QColor("#e5b957") : m_theme.accent();
        painter.setPen(Qt::NoPen);
        painter.setBrush(fill);
        painter.drawRoundedRect(QRectF(2, 2, 60, 60), 12, 12);
        painter.setPen(fill.lightness() > 135 ? QColor("#111111") : QColor("#ffffff"));
        const QString text = m_backend.resting() ? QStringLiteral("Ⅱ")
            : (m_backend.paused() || m_backend.held() ? QStringLiteral("–") : QString::number(indicator.minutes));
        QFont font = QApplication::font();
        font.setBold(true);
        font.setPixelSize(text.size() > 2 ? 23 : 32);
        painter.setFont(font);
        painter.drawText(QRect(0, 0, 64, 64), Qt::AlignCenter, text);
        painter.end();
        icon = QIcon(pixels);
    }
    m_tray.setIcon(icon);
    QString status = tr("Next break in %1").arg(m_backend.remaining());
    if (m_backend.resting()) status = tr("On a break");
    else if (m_backend.paused() || m_backend.held()) status = tr("Paused");
    m_tray.setToolTip(QStringLiteral("Interval · ") + status);
}
