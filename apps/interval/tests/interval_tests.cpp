#include "backend.h"
#include "controller.h"
#include "theme.h"
#include "translator.h"
#include <QApplication>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QTest>
#include <QSignalSpy>

class IntervalTests final : public QObject {
    Q_OBJECT

private slots:
    void restControls() {
        Backend backend(true, true);
        QCOMPARE(backend.minutes(), 50);
        backend.changeMinutes(22);
        QCOMPARE(backend.minutes(), 22);
        QSignalSpy opened(&backend, &Backend::restOpened);
        QSignalSpy closed(&backend, &Backend::restClosed);
        backend.beginRest();
        QVERIFY(backend.resting());
        QCOMPARE(opened.size(), 1);
        backend.snooze();
        QCOMPARE(closed.size(), 1);
        QCOMPARE(backend.remaining(), "05:00");
        backend.restart();
        QCOMPARE(backend.remaining(), "22:00");
        backend.togglePause();
        QVERIFY(backend.paused());
        backend.beginRest(true);
        QVERIFY(!backend.resting());
    }

    void lockAndSleep() {
        Backend backend(true, true);
        backend.beginRest();
        backend.setLocked(true);
        QVERIFY(backend.held());
        QVERIFY(!backend.resting());
        backend.setSleeping(true);
        backend.setLocked(false);
        QVERIFY(backend.held());
        backend.setSleeping(false);
        QVERIFY(!backend.held());
        QCOMPARE(backend.remaining(), "50:00");
        QCOMPARE(backend.week().size(), 7);
        QVERIFY(backend.dayEvents().size() >= 5);
    }

    void windowsLoad() {
        QQuickStyle::setStyle("Material");
        Backend backend(true, true);
        Theme theme;
        Translator translator;
        Controller controller(backend, theme, translator, true);
        controller.show();
        controller.dashboard();
        auto *screen = controller.previewBreak();
        QVERIFY(screen);
        QVERIFY(screen->isVisible());
        QCOMPARE(QGuiApplication::topLevelWindows().size(), 3);
        backend.snooze();
        QTRY_COMPARE(QGuiApplication::topLevelWindows().size(), 2);
    }
};

QTEST_MAIN(IntervalTests)
#include "interval_tests.moc"
