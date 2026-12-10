#include "backend.h"
#include "controller.h"
#include "session.h"
#include "theme.h"
#include "translator.h"
#include <QApplication>
#include <QCommandLineParser>
#include <QDBusConnection>
#include <QDBusInterface>
#include <QIcon>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QSocketNotifier>
#include <QTimer>
#include <csignal>
#include <sys/signalfd.h>
#include <unistd.h>

int main(int argc, char *argv[]) {
    sigset_t signalsToCatch;
    sigemptyset(&signalsToCatch);
    sigaddset(&signalsToCatch, SIGTERM);
    sigaddset(&signalsToCatch, SIGINT);
    sigprocmask(SIG_BLOCK, &signalsToCatch, nullptr);

    QApplication app(argc, argv);
    app.setApplicationName("interval");
    app.setApplicationDisplayName("Interval");
    app.setApplicationVersion("0.1.0");
    app.setDesktopFileName("interval");
    app.setWindowIcon(QIcon(":/interval.svg"));
    app.setQuitOnLastWindowClosed(false);
    QQuickStyle::setStyle("Material");

    QCommandLineParser parser;
    parser.setApplicationDescription("A break timer for Omarchy");
    parser.addHelpOption();
    parser.addVersionOption();
    parser.addOptions({
        {{"b", "background"}, "Start in the tray."},
        {"break", "Show a break now."},
        {"activity", "Show the activity dashboard."},
        {"offline", "Disable market requests."},
        {"preview", "Render without saving activity or claiming the tray."}
    });
    parser.process(app);
    const auto screenshot = qEnvironmentVariable("OMARCHY_LOOK_SCREENSHOT");
    const bool preview = parser.isSet("preview") || !screenshot.isEmpty();
    const QString service = QStringLiteral("io.github.my3rdstory.Interval");
    const QString object = QStringLiteral("/Interval");
    auto bus = QDBusConnection::sessionBus();
    const auto command = parser.isSet("break") ? "rest" : (parser.isSet("activity") ? "dashboard" : "show");
    if (!preview && !bus.registerService(service)) {
        if (!bus.isConnected()) return 1;
        if (!parser.isSet("background")) {
            QDBusInterface existing(service, object, service, bus);
            existing.call(QDBus::NoBlock, command);
        }
        return 0;
    }

    Translator translator;
    app.installTranslator(&translator);
    Theme theme;
    Backend backend(preview, parser.isSet("offline"));
    Controller controller(backend, theme, translator, preview);
    if (!preview && !bus.registerObject(object, &controller, QDBusConnection::ExportAllSlots)) return 1;
    std::unique_ptr<SessionObserver> session;
    if (!preview) session = std::make_unique<SessionObserver>(backend);
    QObject::connect(&app, &QCoreApplication::aboutToQuit, &backend, &Backend::endSession);
    const int signalFd = signalfd(-1, &signalsToCatch, SFD_NONBLOCK | SFD_CLOEXEC);
    std::unique_ptr<QSocketNotifier> termination;
    if (signalFd >= 0) {
        termination = std::make_unique<QSocketNotifier>(signalFd, QSocketNotifier::Read, &app);
        QObject::connect(termination.get(), &QSocketNotifier::activated, &app, [&app, signalFd] {
            signalfd_siginfo info{};
            if (read(signalFd, &info, sizeof info) == sizeof info) app.quit();
        });
    }

    if (parser.isSet("break") && preview) controller.previewBreak();
    else if (parser.isSet("break")) controller.rest();
    else if (parser.isSet("activity")) controller.dashboard();
    else if (!parser.isSet("background")) controller.show();

    if (!screenshot.isEmpty()) {
        QQuickWindow *window = nullptr;
        for (auto *candidate : QGuiApplication::topLevelWindows()) {
            if (candidate->isVisible()) window = qobject_cast<QQuickWindow *>(candidate);
        }
        if (!window) return 1;
        const auto size = qEnvironmentVariable("OMARCHY_LOOK_SIZE").split('x');
        if (size.size() == 2) window->resize(size[0].toInt(), size[1].toInt());
        QTimer::singleShot(900, &app, [window, screenshot, &app] {
            const bool saved = window->grabWindow().save(screenshot);
            app.exit(saved ? 0 : 1);
        });
    }
    const int result = app.exec();
    termination.reset();
    if (signalFd >= 0) close(signalFd);
    return result;
}
