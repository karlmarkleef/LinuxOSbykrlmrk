#include "InstallerController.h"

#include <QFont>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>

int main(int argc, char *argv[]) {
    QGuiApplication app(argc, argv);
    QGuiApplication::setApplicationName(QStringLiteral("mark-installer-ui"));
    QGuiApplication::setApplicationDisplayName(QStringLiteral("Mark Linux Installer"));
    QGuiApplication::setOrganizationName(QStringLiteral("Mark Linux"));
    QGuiApplication::setDesktopFileName(QStringLiteral("mark-installer"));

    QFont defaultFont(QStringLiteral("Inter"));
    defaultFont.setStyleHint(QFont::SansSerif);
    defaultFont.setPixelSize(14);
    app.setFont(defaultFont);

    // Must be set before instantiating QQmlApplicationEngine for deterministic
    // LEOS dark styling under QT_WAYLAND_DISABLE_WINDOWDECORATION=1.
    QQuickStyle::setStyle(QStringLiteral("Basic"));

    markinstaller::InstallerController controller(true);

    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty(QStringLiteral("installerController"), &controller);

    QObject::connect(
        &engine,
        &QQmlApplicationEngine::objectCreationFailed,
        &app,
        []() { QCoreApplication::exit(-1); },
        Qt::QueuedConnection);

    engine.loadFromModule(QStringLiteral("MarkInstaller"), QStringLiteral("Main"));
    if (engine.rootObjects().isEmpty()) {
        return -1;
    }
    return app.exec();
}
