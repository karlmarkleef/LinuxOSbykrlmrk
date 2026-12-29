#include "SystemCatalog.h"

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLocale>
#include <QProcess>
#include <QRegularExpression>
#include <QSet>
#include <QTextStream>
#include <QThread>
#include <QTimeZone>

#include <algorithm>
#include <cmath>
#include <cstdlib>
#include <initializer_list>
#include <iterator>
#include <utility>

namespace markinstaller {

namespace {

QString stripQuotes(const QString &value) {
    QString trimmed = value.trimmed();
    if (trimmed.size() >= 2 &&
        ((trimmed.startsWith(QLatin1Char('"')) && trimmed.endsWith(QLatin1Char('"'))) ||
         (trimmed.startsWith(QLatin1Char('\'')) && trimmed.endsWith(QLatin1Char('\''))))) {
        return trimmed.mid(1, trimmed.size() - 2);
    }
    return trimmed;
}

QString makeSearchBlob(const QStringList &parts) {
    QStringList normalized;
    normalized.reserve(parts.size() * 2);
    for (const QString &part : parts) {
        if (part.isEmpty()) {
            continue;
        }
        const QString lower = part.toLower();
        normalized.append(lower);
        if (lower.contains(QLatin1Char('_'))) {
            QString spaced = lower;
            spaced.replace(QLatin1Char('_'), QLatin1Char(' '));
            normalized.append(spaced);
        }
    }
    return normalized.join(QLatin1Char(' '));
}

QHash<QString, QString> loadCountryNameMap(const QString &zoneinfoRoot) {
    QHash<QString, QString> map = {
        {QStringLiteral("AU"), QStringLiteral("Australia")},
        {QStringLiteral("BR"), QStringLiteral("Brazil")},
        {QStringLiteral("CA"), QStringLiteral("Canada")},
        {QStringLiteral("CH"), QStringLiteral("Switzerland")},
        {QStringLiteral("CN"), QStringLiteral("China")},
        {QStringLiteral("DE"), QStringLiteral("Germany")},
        {QStringLiteral("DK"), QStringLiteral("Denmark")},
        {QStringLiteral("ES"), QStringLiteral("Spain")},
        {QStringLiteral("FI"), QStringLiteral("Finland")},
        {QStringLiteral("FR"), QStringLiteral("France")},
        {QStringLiteral("GB"), QStringLiteral("United Kingdom Britain UK")},
        {QStringLiteral("ID"), QStringLiteral("Indonesia")},
        {QStringLiteral("IN"), QStringLiteral("India")},
        {QStringLiteral("IT"), QStringLiteral("Italy")},
        {QStringLiteral("JP"), QStringLiteral("Japan")},
        {QStringLiteral("KR"), QStringLiteral("South Korea")},
        {QStringLiteral("MY"), QStringLiteral("Malaysia")},
        {QStringLiteral("NL"), QStringLiteral("Netherlands")},
        {QStringLiteral("NO"), QStringLiteral("Norway")},
        {QStringLiteral("NZ"), QStringLiteral("New Zealand")},
        {QStringLiteral("PH"), QStringLiteral("Philippines")},
        {QStringLiteral("PL"), QStringLiteral("Poland")},
        {QStringLiteral("PT"), QStringLiteral("Portugal")},
        {QStringLiteral("RU"), QStringLiteral("Russia")},
        {QStringLiteral("SE"), QStringLiteral("Sweden")},
        {QStringLiteral("SG"), QStringLiteral("Singapore")},
        {QStringLiteral("TH"), QStringLiteral("Thailand")},
        {QStringLiteral("TW"), QStringLiteral("Taiwan")},
        {QStringLiteral("US"), QStringLiteral("United States USA")},
        {QStringLiteral("VN"), QStringLiteral("Vietnam")},
    };

    QFile isoFile(QDir(zoneinfoRoot).filePath(QStringLiteral("iso3166.tab")));
    if (isoFile.open(QIODevice::ReadOnly | QIODevice::Text)) {
        QTextStream in(&isoFile);
        while (!in.atEnd()) {
            const QString line = in.readLine().trimmed();
            if (line.isEmpty() || line.startsWith(QLatin1Char('#'))) {
                continue;
            }
            const QStringList cols = line.split(QLatin1Char('\t'));
            if (cols.size() >= 2) {
                const QString code = cols.at(0).trimmed().toUpper();
                const QString name = cols.at(1).trimmed();
                if (!code.isEmpty() && !name.isEmpty()) {
                    if (!map.contains(code)) {
                        map.insert(code, name);
                    }
                }
            }
        }
    }
    return map;
}

TimezoneEntry buildTimezoneEntry(
    const QString &ianaId,
    const QString &countryCodes,
    const QString &countryNames,
    const QString &comment,
    const QDateTime &nowUtc) {
    TimezoneEntry entry;
    entry.id = ianaId;
    const qsizetype firstSlash = ianaId.indexOf(QLatin1Char('/'));
    const qsizetype lastSlash = ianaId.lastIndexOf(QLatin1Char('/'));
    if (firstSlash > 0) {
        entry.region = ianaId.left(firstSlash);
        entry.city = ianaId.mid(lastSlash + 1);
        entry.city.replace(QLatin1Char('_'), QLatin1Char(' '));
    } else {
        entry.region = QStringLiteral("Universal");
        entry.city = ianaId;
    }
    entry.countryCodes = countryCodes;
    entry.countryNames = countryNames;
    entry.comment = comment;
    entry.utcOffset = SystemCatalog::timezoneUtcOffset(ianaId, nowUtc);
    entry.searchBlob = makeSearchBlob({
        entry.id,
        entry.region,
        entry.city,
        entry.countryCodes,
        entry.countryNames,
        entry.comment,
        entry.utcOffset,
    });
    return entry;
}

bool parseReadOnlyFlag(const QJsonValue &val) {
    if (val.isBool()) {
        return val.toBool();
    }
    if (val.isDouble()) {
        return val.toInteger(0) != 0;
    }
    if (val.isString()) {
        const QString s = val.toString().trimmed().toLower();
        return s == QLatin1String("1") || s == QLatin1String("true");
    }
    return false;
}

qint64 parseSizeBytes(const QJsonValue &val, bool *ok) {
    *ok = false;
    if (val.isDouble()) {
        const qint64 n = val.toInteger(-1);
        if (n >= 0) {
            *ok = true;
            return n;
        }
    } else if (val.isString()) {
        bool parsed = false;
        const qint64 n = val.toString().trimmed().toLongLong(&parsed);
        if (parsed && n >= 0) {
            *ok = true;
            return n;
        }
    }
    return 0;
}

QString runCommandOutput(const QString &program, const QStringList &args, int timeoutMs = 3000) {
    QProcess proc;
    proc.start(program, args);
    if (!proc.waitForStarted(timeoutMs)) {
        return {};
    }
    if (!proc.waitForFinished(timeoutMs)) {
        proc.kill();
        proc.waitForFinished(500);
        return {};
    }
    if (proc.exitStatus() != QProcess::NormalExit || proc.exitCode() != 0) {
        return {};
    }
    return QString::fromUtf8(proc.readAllStandardOutput()).trimmed();
}

const QSet<QString> &reservedUsernames() {
    static const QSet<QString> kReserved = {
        QStringLiteral("root"),
        QStringLiteral("daemon"),
        QStringLiteral("bin"),
        QStringLiteral("sys"),
        QStringLiteral("nobody"),
        QStringLiteral("sync"),
        QStringLiteral("games"),
        QStringLiteral("mail"),
        QStringLiteral("man"),
        QStringLiteral("lp"),
        QStringLiteral("proxy"),
        QStringLiteral("shutdown"),
        QStringLiteral("halt"),
        QStringLiteral("systemd-network"),
        QStringLiteral("systemd-resolve"),
        QStringLiteral("systemd-timesyncd"),
        QStringLiteral("systemd-journal-remote"),
        QStringLiteral("systemd-remount-maker"),
    };
    return kReserved;
}

}  // namespace

MachineInfo SystemCatalog::detectMachineInfo(
    const QString &osReleasePath,
    const QString &cpuinfoPath,
    const QString &meminfoPath,
    const QString &efiPath,
    const QString &logoFilePath,
    bool probeHardwareCommand) {
    MachineInfo info;

    // 1. /etc/os-release
    QFile osRelease(osReleasePath);
    if (osRelease.open(QIODevice::ReadOnly | QIODevice::Text)) {
        QString versionId;
        QString versionField;
        QString buildId;
        QTextStream in(&osRelease);
        while (!in.atEnd()) {
            const QString line = in.readLine().trimmed();
            if (line.isEmpty() || line.startsWith(QLatin1Char('#'))) {
                continue;
            }
            const qsizetype eq = line.indexOf(QLatin1Char('='));
            if (eq <= 0) {
                continue;
            }
            const QString key = line.left(eq).trimmed();
            const QString value = stripQuotes(line.mid(eq + 1));
            if (key == QLatin1String("NAME") && !value.isEmpty()) {
                info.osName = value;
            } else if (key == QLatin1String("PRETTY_NAME") && !value.isEmpty()) {
                info.osPrettyName = value;
            } else if (key == QLatin1String("VERSION_ID") && !value.isEmpty()) {
                versionId = value;
            } else if (key == QLatin1String("VERSION") && !value.isEmpty()) {
                versionField = value;
            } else if (key == QLatin1String("BUILD_ID") && !value.isEmpty()) {
                buildId = value;
            }
        }
        if (!versionId.isEmpty()) {
            info.osVersion = versionId;
        } else if (!versionField.isEmpty()) {
            info.osVersion = versionField;
        } else if (!buildId.isEmpty()) {
            info.osVersion = buildId;
        }
    }

    // 2. Branding logo
    const QFileInfo logoInfo(logoFilePath);
    if (logoInfo.exists() && logoInfo.isFile()) {
        info.logoPath = logoInfo.absoluteFilePath();
        info.hasLogo = true;
    }

    // 3. /proc/cpuinfo
    QFile cpuinfo(cpuinfoPath);
    if (cpuinfo.open(QIODevice::ReadOnly | QIODevice::Text)) {
        int processorCount = 0;
        QString model;
        QString fallbackHardware;
        QTextStream in(&cpuinfo);
        while (!in.atEnd()) {
            const QString line = in.readLine();
            if (line.startsWith(QLatin1String("processor"))) {
                ++processorCount;
            } else if (model.isEmpty() && line.startsWith(QLatin1String("model name"))) {
                const qsizetype colon = line.indexOf(QLatin1Char(':'));
                if (colon >= 0) {
                    model = line.mid(colon + 1).trimmed();
                }
            } else if (fallbackHardware.isEmpty() && line.startsWith(QLatin1String("Hardware"))) {
                const qsizetype colon = line.indexOf(QLatin1Char(':'));
                if (colon >= 0) {
                    fallbackHardware = line.mid(colon + 1).trimmed();
                }
            }
        }
        if (!model.isEmpty()) {
            info.cpuModel = model;
        } else if (!fallbackHardware.isEmpty()) {
            info.cpuModel = fallbackHardware;
        }
        if (processorCount > 0) {
            info.cpuThreads = processorCount;
        } else {
            info.cpuThreads = std::max(1, QThread::idealThreadCount());
        }
    } else {
        info.cpuThreads = std::max(1, QThread::idealThreadCount());
    }

    // 4. /proc/meminfo
    QFile meminfo(meminfoPath);
    if (meminfo.open(QIODevice::ReadOnly | QIODevice::Text)) {
        QTextStream in(&meminfo);
        while (!in.atEnd()) {
            const QString line = in.readLine().trimmed();
            if (line.startsWith(QLatin1String("MemTotal:"))) {
                const QStringList parts = line.split(QRegularExpression(QStringLiteral("\\s+")), Qt::SkipEmptyParts);
                if (parts.size() >= 2) {
                    bool ok = false;
                    const qint64 kb = parts.at(1).toLongLong(&ok);
                    if (ok && kb > 0) {
                        info.ramBytes = kb * 1024LL;
                        info.ramDisplay = humanSize(info.ramBytes);
                    }
                }
                break;
            }
        }
    }

    // 5. Firmware mode
    const QFileInfo efiInfo(efiPath);
    info.firmwareMode = (efiInfo.exists() && efiInfo.isDir())
                            ? QStringLiteral("UEFI")
                            : QStringLiteral("Legacy BIOS");

    // 6. Recommended performance profile via mark-hardware --profile-name
    if (probeHardwareCommand) {
        const QString detected = runCommandOutput(
            QStringLiteral("mark-hardware"),
            {QStringLiteral("--profile-name")},
            3000);
        if (detected == QLatin1String("Ultra Lite") ||
            detected == QLatin1String("Balanced") ||
            detected == QLatin1String("Cinematic")) {
            info.recommendedProfile = detected;
        }
    }

    return info;
}

QList<LocaleEntry> SystemCatalog::curatedLocales() {
    struct RawLocale {
        const char *id;
        const char *name;
        const char *nativeName;
    };
    static const RawLocale kCurated[] = {
        {"en_US.UTF-8", "English (United States)", "English (US)"},
        {"vi_VN.UTF-8", "Vietnamese (Vietnam)", "Ti\u1ebfng Vi\u1ec7t"},
        {"en_GB.UTF-8", "English (United Kingdom)", "English (UK)"},
        {"de_DE.UTF-8", "German (Germany)", "Deutsch"},
        {"fr_FR.UTF-8", "French (France)", "Fran\u00e7ais"},
        {"es_ES.UTF-8", "Spanish (Spain)", "Espa\u00f1ol"},
        {"ja_JP.UTF-8", "Japanese (Japan)", "\u65e5\u672c\u8a9e"},
        {"ko_KR.UTF-8", "Korean (South Korea)", "\ud55c\uad6d\uc5b4"},
        {"zh_CN.UTF-8", "Chinese (Simplified, China)", "\u7b80\u4f53\u4e2d\u6587"},
        {"pt_BR.UTF-8", "Portuguese (Brazil)", "Portugu\u00eas (Brasil)"},
        {"ru_RU.UTF-8", "Russian (Russia)", "\u0420\u0443\u0441\u0441\u043a\u0438\u0439"},
        {"C.UTF-8", "POSIX / Neutral (UTF-8)", "C.UTF-8"},
        {"it_IT.UTF-8", "Italian (Italy)", "Italiano"},
        {"nl_NL.UTF-8", "Dutch (Netherlands)", "Nederlands"},
        {"pl_PL.UTF-8", "Polish (Poland)", "Polski"},
        {"pt_PT.UTF-8", "Portuguese (Portugal)", "Portugu\u00eas"},
        {"sv_SE.UTF-8", "Swedish (Sweden)", "Svenska"},
        {"nb_NO.UTF-8", "Norwegian Bokm\u00e5l (Norway)", "Norsk bokm\u00e5l"},
        {"da_DK.UTF-8", "Danish (Denmark)", "Dansk"},
        {"fi_FI.UTF-8", "Finnish (Finland)", "Suomi"},
        {"zh_TW.UTF-8", "Chinese (Traditional, Taiwan)", "\u7e41\u9ad4\u4e2d\u6587"},
        {"en_AU.UTF-8", "English (Australia)", "English (AU)"},
        {"en_CA.UTF-8", "English (Canada)", "English (CA)"},
        {"es_MX.UTF-8", "Spanish (Mexico)", "Espa\u00f1ol (M\u00e9xico)"},
        {"fr_CA.UTF-8", "French (Canada)", "Fran\u00e7ais (Canada)"},
        {"de_CH.UTF-8", "German (Switzerland)", "Deutsch (Schweiz)"},
        {"th_TH.UTF-8", "Thai (Thailand)", "\u0e44\u0e17\u0e22"},
        {"id_ID.UTF-8", "Indonesian (Indonesia)", "Bahasa Indonesia"},
        {"tr_TR.UTF-8", "Turkish (Turkey)", "T\u00fcrk\u00e7e"},
        {"uk_UA.UTF-8", "Ukrainian (Ukraine)", "\u0423\u043a\u0440\u0430\u0457\u043d\u0441\u044c\u043a\u0430"},
    };

    QList<LocaleEntry> list;
    list.reserve(static_cast<qsizetype>(std::size(kCurated)));
    for (const RawLocale &raw : kCurated) {
        LocaleEntry entry;
        entry.id = QString::fromUtf8(raw.id);
        entry.name = QString::fromUtf8(raw.name);
        entry.nativeName = QString::fromUtf8(raw.nativeName);
        entry.searchBlob = makeSearchBlob({entry.id, entry.name, entry.nativeName});
        list.append(entry);
    }
    return list;
}

QList<LocaleEntry> SystemCatalog::loadLocales(const QString &supportedPath) {
    QList<LocaleEntry> locales = curatedLocales();
    QSet<QString> seen;
    seen.reserve(locales.size() + 256);
    for (const LocaleEntry &entry : locales) {
        seen.insert(entry.id);
    }

    QFile file(supportedPath);
    if (!file.open(QIODevice::ReadOnly | QIODevice::Text)) {
        return locales;
    }

    static const QRegularExpression kBaseLocaleRe(QStringLiteral("^[a-z]{2,3}_[A-Z]{2}$"));
    static const QRegularExpression kUtf8LocaleRe(QStringLiteral("^(?:C\\.UTF-8|[a-z]{2,3}_[A-Z]{2}\\.UTF-8)$"));

    QList<LocaleEntry> extras;
    QTextStream in(&file);
    while (!in.atEnd()) {
        const QString line = in.readLine().trimmed();
        if (line.isEmpty() || line.startsWith(QLatin1Char('#'))) {
            continue;
        }
        const QStringList parts = line.split(QRegularExpression(QStringLiteral("\\s+")), Qt::SkipEmptyParts);
        if (parts.size() < 2 || parts.at(1) != QLatin1String("UTF-8")) {
            continue;
        }
        QString id = parts.at(0);
        if (kBaseLocaleRe.match(id).hasMatch()) {
            id.append(QStringLiteral(".UTF-8"));
        }
        if (!kUtf8LocaleRe.match(id).hasMatch() || seen.contains(id)) {
            continue;
        }
        seen.insert(id);

        const QString localeBase = id.left(id.indexOf(QLatin1Char('.')));
        const QLocale qLoc(localeBase);
        QString displayName;
        if (qLoc.language() != QLocale::C) {
            const QString langName = QLocale::languageToString(qLoc.language());
            const QString territoryName = QLocale::territoryToString(qLoc.territory());
            if (!territoryName.isEmpty() && territoryName != QLatin1String("Default")) {
                displayName = QStringLiteral("%1 (%2)").arg(langName, territoryName);
            } else {
                displayName = langName;
            }
        } else {
            displayName = id;
        }

        LocaleEntry entry;
        entry.id = id;
        entry.name = displayName;
        entry.nativeName = qLoc.nativeLanguageName().isEmpty() ? id : qLoc.nativeLanguageName();
        entry.searchBlob = makeSearchBlob({entry.id, entry.name, entry.nativeName});
        extras.append(entry);
    }

    std::sort(extras.begin(), extras.end(), [](const LocaleEntry &a, const LocaleEntry &b) {
        return a.name.compare(b.name, Qt::CaseInsensitive) < 0;
    });
    locales.append(extras);
    return locales;
}

QList<LocaleEntry> SystemCatalog::curatedRegionLocales() {
    static const QStringList kRegionIds = {
        QStringLiteral("en_US.UTF-8"),
        QStringLiteral("vi_VN.UTF-8"),
        QStringLiteral("en_GB.UTF-8"),
        QStringLiteral("de_DE.UTF-8"),
        QStringLiteral("fr_FR.UTF-8"),
        QStringLiteral("es_ES.UTF-8"),
        QStringLiteral("ja_JP.UTF-8"),
        QStringLiteral("ko_KR.UTF-8"),
        QStringLiteral("zh_CN.UTF-8"),
        QStringLiteral("pt_BR.UTF-8"),
        QStringLiteral("ru_RU.UTF-8"),
        QStringLiteral("C.UTF-8"),
    };
    const QList<LocaleEntry> curated = curatedLocales();
    QList<LocaleEntry> regions;
    regions.reserve(kRegionIds.size());
    for (const QString &id : kRegionIds) {
        for (const LocaleEntry &entry : curated) {
            if (entry.id == id) {
                regions.append(entry);
                break;
            }
        }
    }
    return regions;
}

QList<DateFormatEntry> SystemCatalog::dateFormats() {
    return {
        {
            QStringLiteral("24h-iso"),
            QStringLiteral("ISO 24-hour"),
            QStringLiteral("YYYY-MM-DD HH:MM"),
            QStringLiteral("yyyy-MM-dd HH:mm"),
        },
        {
            QStringLiteral("24h-dmy"),
            QStringLiteral("Day / Month / Year (24h)"),
            QStringLiteral("DD/MM/YYYY HH:MM"),
            QStringLiteral("dd/MM/yyyy HH:mm"),
        },
        {
            QStringLiteral("12h-mdy"),
            QStringLiteral("Month / Day / Year (12h)"),
            QStringLiteral("MM/DD/YYYY hh:mm AM/PM"),
            QStringLiteral("MM/dd/yyyy hh:mm AP"),
        },
    };
}

QString SystemCatalog::dateFormatLabel(const QString &formatId) {
    const QList<DateFormatEntry> formats = dateFormats();
    for (const DateFormatEntry &entry : formats) {
        if (entry.id == formatId) {
            return entry.label;
        }
    }
    return formatId;
}

QString SystemCatalog::formatDateTime(const QDateTime &dateTime, const QString &formatId) {
    const QList<DateFormatEntry> formats = dateFormats();
    for (const DateFormatEntry &entry : formats) {
        if (entry.id == formatId) {
            return QLocale::c().toString(dateTime, entry.qtFormat);
        }
    }
    return QLocale::c().toString(dateTime, QStringLiteral("yyyy-MM-dd HH:mm"));
}

QString SystemCatalog::formatUtcOffset(int offsetSeconds) {
    const QChar sign = offsetSeconds < 0 ? QLatin1Char('-') : QLatin1Char('+');
    const int absSeconds = std::abs(offsetSeconds);
    const int hours = absSeconds / 3600;
    const int minutes = (absSeconds % 3600) / 60;
    return QStringLiteral("UTC%1%2:%3")
        .arg(sign)
        .arg(hours, 2, 10, QLatin1Char('0'))
        .arg(minutes, 2, 10, QLatin1Char('0'));
}

QString SystemCatalog::timezoneUtcOffset(const QString &ianaId, const QDateTime &referenceUtc) {
    const QTimeZone tz(ianaId.toUtf8());
    if (!tz.isValid()) {
        return QStringLiteral("Invalid");
    }
    return formatUtcOffset(tz.offsetFromUtc(referenceUtc));
}

QList<TimezoneEntry> SystemCatalog::loadTimezones(const QString &zoneinfoRoot) {
    const QDateTime nowUtc = QDateTime::currentDateTimeUtc();
    const QHash<QString, QString> countryMap = loadCountryNameMap(zoneinfoRoot);

    QList<TimezoneEntry> entries;
    QSet<QString> seen;

    const QStringList tabCandidates = {
        QDir(zoneinfoRoot).filePath(QStringLiteral("zone1970.tab")),
        QDir(zoneinfoRoot).filePath(QStringLiteral("zone.tab")),
    };

    for (const QString &tabPath : tabCandidates) {
        QFile tabFile(tabPath);
        if (!tabFile.open(QIODevice::ReadOnly | QIODevice::Text)) {
            continue;
        }
        QTextStream in(&tabFile);
        while (!in.atEnd()) {
            const QString line = in.readLine().trimmed();
            if (line.isEmpty() || line.startsWith(QLatin1Char('#'))) {
                continue;
            }
            const QStringList cols = line.split(QLatin1Char('\t'));
            if (cols.size() < 3) {
                continue;
            }
            const QString codesRaw = cols.at(0).trimmed();
            const QString zoneId = cols.at(2).trimmed();
            const QString comment = cols.size() >= 4 ? cols.at(3).trimmed() : QString();
            if (zoneId.isEmpty() || seen.contains(zoneId)) {
                continue;
            }
            if (!isValidTimezone(zoneId, zoneinfoRoot)) {
                continue;
            }
            seen.insert(zoneId);

            QStringList names;
            const QStringList codeList = codesRaw.split(QLatin1Char(','), Qt::SkipEmptyParts);
            for (const QString &code : codeList) {
                const QString upperCode = code.trimmed().toUpper();
                const QString resolved = countryMap.value(upperCode);
                if (!resolved.isEmpty() && !names.contains(resolved)) {
                    names.append(resolved);
                }
            }

            entries.append(buildTimezoneEntry(
                zoneId,
                codesRaw,
                names.join(QStringLiteral(", ")),
                comment,
                nowUtc));
        }
        if (!entries.isEmpty()) {
            break;
        }
    }

    // Fallback curated catalog when tab files are absent in a minimal test environment.
    if (entries.isEmpty()) {
        struct FallbackTz {
            const char *id;
            const char *codes;
            const char *countries;
            const char *comment;
        };
        static const FallbackTz kFallback[] = {
            {"Asia/Ho_Chi_Minh", "VN", "Vietnam", "Ho Chi Minh City / Vietnam"},
            {"Asia/Singapore", "SG", "Singapore", "Singapore"},
            {"Asia/Tokyo", "JP", "Japan", "Tokyo"},
            {"Asia/Seoul", "KR", "South Korea", "Seoul"},
            {"Asia/Bangkok", "TH", "Thailand", "Bangkok"},
            {"Asia/Shanghai", "CN", "China", "Beijing Time"},
            {"Asia/Kolkata", "IN", "India", "India Standard Time"},
            {"Europe/London", "GB", "United Kingdom Britain UK", "London"},
            {"Europe/Berlin", "DE", "Germany", "Berlin"},
            {"Europe/Paris", "FR", "France", "Paris"},
            {"Europe/Madrid", "ES", "Spain", "Madrid"},
            {"Europe/Moscow", "RU", "Russia", "Moscow"},
            {"America/New_York", "US", "United States USA", "Eastern Time"},
            {"America/Chicago", "US", "United States USA", "Central Time"},
            {"America/Denver", "US", "United States USA", "Mountain Time"},
            {"America/Los_Angeles", "US", "United States USA", "Pacific Time"},
            {"America/Toronto", "CA", "Canada", "Toronto"},
            {"America/Sao_Paulo", "BR", "Brazil", "Sao Paulo"},
            {"Australia/Sydney", "AU", "Australia", "Sydney"},
            {"Pacific/Auckland", "NZ", "New Zealand", "Auckland"},
        };
        const bool rootExists = QFileInfo(zoneinfoRoot).isDir();
        for (const FallbackTz &tz : kFallback) {
            const QString id = QString::fromUtf8(tz.id);
            if (rootExists && !isValidTimezone(id, zoneinfoRoot)) {
                continue;
            }
            seen.insert(id);
            entries.append(buildTimezoneEntry(
                id,
                QString::fromUtf8(tz.codes),
                QString::fromUtf8(tz.countries),
                QString::fromUtf8(tz.comment),
                nowUtc));
        }
    }

    // Ensure UTC is present whenever valid (zone1970.tab does not list UTC).
    if (!seen.contains(QStringLiteral("UTC")) &&
        (!QFileInfo(zoneinfoRoot).isDir() || isValidTimezone(QStringLiteral("UTC"), zoneinfoRoot))) {
        entries.append(buildTimezoneEntry(
            QStringLiteral("UTC"),
            QString(),
            QStringLiteral("Coordinated Universal Time"),
            QStringLiteral("Universal Time"),
            nowUtc));
    }

    std::sort(entries.begin(), entries.end(), [](const TimezoneEntry &a, const TimezoneEntry &b) {
        return a.id.compare(b.id, Qt::CaseInsensitive) < 0;
    });
    return entries;
}

QStringList SystemCatalog::quickTimezones() {
    return {
        QStringLiteral("Asia/Ho_Chi_Minh"),
        QStringLiteral("UTC"),
        QStringLiteral("Asia/Singapore"),
        QStringLiteral("Asia/Tokyo"),
        QStringLiteral("Europe/London"),
        QStringLiteral("America/New_York"),
    };
}

QList<KeyboardLayoutEntry> SystemCatalog::keyboardLayouts() {
    auto makeEntry = [](const char *id,
                        const char *name,
                        std::initializer_list<std::pair<const char *, const char *>> variants) {
        KeyboardLayoutEntry entry;
        entry.id = QString::fromUtf8(id);
        entry.name = QString::fromUtf8(name);
        entry.label = QStringLiteral("%1 (%2)").arg(entry.name, entry.id);
        entry.variants.append({QString(), QStringLiteral("Default")});
        for (const auto &v : variants) {
            entry.variants.append({QString::fromUtf8(v.first), QString::fromUtf8(v.second)});
        }
        entry.searchBlob = makeSearchBlob({entry.id, entry.name, entry.label});
        return entry;
    };

    return {
        makeEntry("us", "English US", {
            {"intl", "US International (with dead keys)"},
            {"altgr-intl", "US International (AltGr dead keys)"},
            {"dvorak", "Dvorak"},
            {"colemak", "Colemak"},
        }),
        makeEntry("vn", "Vietnamese", {
            {"fr", "Vietnamese (French AZERTY base)"},
            {"us", "Vietnamese (US QWERTY base)"},
        }),
        makeEntry("gb", "English UK", {
            {"extd", "UK Extended"},
            {"mac", "UK Macintosh"},
            {"dvorak", "UK Dvorak"},
        }),
        makeEntry("de", "German", {
            {"nodeadkeys", "No dead keys"},
            {"mac", "German Macintosh"},
            {"neo", "Neo 2"},
        }),
        makeEntry("fr", "French", {
            {"oss", "French Alternative (OSS)"},
            {"latin9", "French Latin-9"},
            {"azerty", "French AZERTY"},
            {"bepo", "French B\u00c9PO"},
        }),
        makeEntry("es", "Spanish", {
            {"nodeadkeys", "No dead keys"},
            {"deadtilde", "Dead tilde"},
            {"mac", "Spanish Macintosh"},
        }),
        makeEntry("it", "Italian", {
            {"nodeadkeys", "No dead keys"},
            {"mac", "Italian Macintosh"},
        }),
        makeEntry("pt", "Portuguese", {
            {"nodeadkeys", "No dead keys"},
            {"mac", "Portuguese Macintosh"},
        }),
        makeEntry("br", "Portuguese Brazil", {
            {"abnt2", "ABNT2"},
            {"nodeadkeys", "No dead keys"},
        }),
        makeEntry("ru", "Russian", {
            {"phonetic", "Phonetic"},
            {"typewriter", "Typewriter"},
            {"legacy", "Legacy"},
        }),
        makeEntry("cn", "Chinese", {
            {"altgr-pinyin", "Hanyu Pinyin (AltGr)"},
        }),
        makeEntry("jp", "Japanese", {
            {"kana", "Kana"},
            {"mac", "Japanese Macintosh"},
        }),
        makeEntry("kr", "Korean", {
            {"kr104", "101/104-key compatible"},
        }),
        makeEntry("au", "English Australia", {}),
        makeEntry("ca", "Canadian", {
            {"fr", "Canadian French"},
            {"multix", "Canadian Multilingual"},
            {"eng", "Canadian English"},
        }),
        makeEntry("pl", "Polish", {
            {"qwertz", "QWERTZ"},
            {"dvorak", "Polish Dvorak"},
        }),
        makeEntry("nl", "Dutch", {
            {"std", "Standard"},
            {"mac", "Dutch Macintosh"},
        }),
        makeEntry("se", "Swedish", {
            {"nodeadkeys", "No dead keys"},
            {"svdvorak", "Svdvorak"},
        }),
        makeEntry("no", "Norwegian", {
            {"nodeadkeys", "No dead keys"},
            {"mac", "Norwegian Macintosh"},
        }),
        makeEntry("dk", "Danish", {
            {"nodeadkeys", "No dead keys"},
            {"mac", "Danish Macintosh"},
        }),
        makeEntry("fi", "Finnish", {
            {"classic", "Classic"},
            {"mac", "Finnish Macintosh"},
        }),
        makeEntry("ch", "Swiss", {
            {"de_nodeadkeys", "Swiss German (no dead keys)"},
            {"fr", "Swiss French"},
            {"fr_nodeadkeys", "Swiss French (no dead keys)"},
        }),
    };
}

QList<KeyboardVariantEntry> SystemCatalog::keyboardVariantsForLayout(const QString &layoutId) {
    const QList<KeyboardLayoutEntry> layouts = keyboardLayouts();
    for (const KeyboardLayoutEntry &entry : layouts) {
        if (entry.id == layoutId) {
            return entry.variants;
        }
    }
    return {{QString(), QStringLiteral("Default")}};
}

QString SystemCatalog::keyboardLayoutLabel(const QString &layoutId) {
    const QList<KeyboardLayoutEntry> layouts = keyboardLayouts();
    for (const KeyboardLayoutEntry &entry : layouts) {
        if (entry.id == layoutId) {
            return entry.label;
        }
    }
    return layoutId;
}

QString SystemCatalog::keyboardVariantLabel(const QString &layoutId, const QString &variantId) {
    if (variantId.isEmpty()) {
        return QStringLiteral("Default");
    }
    const QList<KeyboardVariantEntry> variants = keyboardVariantsForLayout(layoutId);
    for (const KeyboardVariantEntry &variant : variants) {
        if (variant.id == variantId) {
            return variant.label;
        }
    }
    return variantId;
}

QStringList SystemCatalog::performanceProfiles() {
    return {
        QStringLiteral("Ultra Lite"),
        QStringLiteral("Balanced"),
        QStringLiteral("Cinematic"),
        QStringLiteral("Custom"),
    };
}

QStringList SystemCatalog::filesystems() {
    return {
        QStringLiteral("ext4"),
        QStringLiteral("btrfs"),
    };
}

QString SystemCatalog::humanSize(qint64 bytes) {
    if (bytes <= 0) {
        return QStringLiteral("0.0 GiB");
    }
    constexpr double kGiB = 1024.0 * 1024.0 * 1024.0;
    constexpr double kTiB = kGiB * 1024.0;
    if (static_cast<double>(bytes) >= kTiB) {
        return QStringLiteral("%1 TiB").arg(static_cast<double>(bytes) / kTiB, 0, 'f', 2);
    }
    return QStringLiteral("%1 GiB").arg(static_cast<double>(bytes) / kGiB, 0, 'f', 1);
}

bool SystemCatalog::isDeviceOrPartitionOf(const QString &diskPath, const QString &candidatePath) {
    if (diskPath.isEmpty() || candidatePath.isEmpty()) {
        return false;
    }
    if (candidatePath == diskPath) {
        return true;
    }
    if (!isValidDiskPath(diskPath) || !candidatePath.startsWith(diskPath)) {
        return false;
    }
    const QString suffix = candidatePath.mid(diskPath.size());
    if (diskPath.startsWith(QLatin1String("/dev/nvme")) ||
        diskPath.startsWith(QLatin1String("/dev/mmcblk")) ||
        diskPath.startsWith(QLatin1String("/dev/loop"))) {
        static const QRegularExpression kPPartRe(QStringLiteral("^p[0-9]+$"));
        return kPPartRe.match(suffix).hasMatch();
    }
    static const QRegularExpression kStdPartRe(QStringLiteral("^[0-9]+$"));
    return kStdPartRe.match(suffix).hasMatch();
}

DiskScanResult SystemCatalog::parseLsblkJson(
    const QByteArray &jsonBytes,
    const QString &liveMediumPath) {
    DiskScanResult result;
    result.liveMediumDisk = liveMediumPath.trimmed();

    QJsonParseError parseError;
    const QJsonDocument doc = QJsonDocument::fromJson(jsonBytes, &parseError);
    if (parseError.error != QJsonParseError::NoError || !doc.isObject()) {
        result.error = QStringLiteral("Could not parse lsblk output: %1").arg(parseError.errorString());
        return result;
    }

    const QJsonArray devices = doc.object().value(QStringLiteral("blockdevices")).toArray();
    for (const QJsonValue &itemVal : devices) {
        if (!itemVal.isObject()) {
            continue;
        }
        const QJsonObject obj = itemVal.toObject();
        const QString type = obj.value(QStringLiteral("type")).toString().trimmed();
        const QString path = obj.value(QStringLiteral("path")).toString().trimmed();
        if (type != QLatin1String("disk") || path.isEmpty()) {
            continue;
        }
        if (!isValidDiskPath(path)) {
            continue;
        }

        if (!result.liveMediumDisk.isEmpty() &&
            (isDeviceOrPartitionOf(path, result.liveMediumDisk) ||
             isDeviceOrPartitionOf(result.liveMediumDisk, path))) {
            result.excludedLiveMedium = true;
            continue;
        }

        if (parseReadOnlyFlag(obj.value(QStringLiteral("ro")))) {
            ++result.excludedReadOnlyCount;
            continue;
        }

        bool sizeOk = false;
        const qint64 sizeBytes = parseSizeBytes(obj.value(QStringLiteral("size")), &sizeOk);
        if (!sizeOk || sizeBytes < kMinimumDiskBytes) {
            ++result.excludedSmallCount;
            continue;
        }

        QString model = obj.value(QStringLiteral("model")).toString().trimmed();
        if (model.isEmpty()) {
            model = QStringLiteral("Unknown model");
        }

        DiskEntry entry;
        entry.path = path;
        entry.sizeBytes = sizeBytes;
        entry.sizeDisplay = humanSize(sizeBytes);
        entry.model = model;
        result.disks.append(entry);
    }

    std::sort(result.disks.begin(), result.disks.end(), [](const DiskEntry &a, const DiskEntry &b) {
        return a.path < b.path;
    });
    return result;
}

StorageTopologyResult SystemCatalog::parseStorageTopologyJson(const QByteArray &jsonBytes) {
    StorageTopologyResult result;

    QJsonParseError parseError;
    const QJsonDocument doc = QJsonDocument::fromJson(jsonBytes, &parseError);
    if (parseError.error != QJsonParseError::NoError || !doc.isObject()) {
        result.error = QStringLiteral("Could not parse storage topology JSON: %1").arg(parseError.errorString());
        return result;
    }

    const QJsonObject root = doc.object();
    result.firmwareMode = root.value(QStringLiteral("firmware_mode")).toString().trimmed();
    result.liveMediumDisk = root.value(QStringLiteral("live_medium_disk")).toString().trimmed();
    result.windowsDetected = root.value(QStringLiteral("windows_detected")).toBool(false);
    result.shrinkGuidance = root.value(QStringLiteral("shrink_guidance")).toString().trimmed();

    const QJsonValue winBootVal = root.value(QStringLiteral("windows_boot"));
    if (winBootVal.isObject()) {
        const QJsonObject wb = winBootVal.toObject();
        result.windowsBoot.espPath = wb.value(QStringLiteral("esp_path")).toString().trimmed();
        result.windowsBoot.espDisk = wb.value(QStringLiteral("esp_disk")).toString().trimmed();
        result.windowsBoot.espUuid = wb.value(QStringLiteral("esp_uuid")).toString().trimmed();
        result.windowsBoot.bootmgfwRelpath = wb.value(QStringLiteral("bootmgfw_relpath")).toString().trimmed();
    }

    auto parsePartitionObj = [](const QJsonObject &obj, const QString &fallbackDisk) -> PartitionEntry {
        PartitionEntry p;
        p.path = obj.value(QStringLiteral("path")).toString().trimmed();
        p.parentDisk = obj.value(QStringLiteral("parent_disk")).toString().trimmed();
        if (p.parentDisk.isEmpty()) {
            p.parentDisk = fallbackDisk;
        }
        p.partNumber = obj.value(QStringLiteral("part_number")).toInt(0);
        bool okStart = false;
        p.startSector = parseSizeBytes(obj.value(QStringLiteral("start_sector")), &okStart);
        bool okEnd = false;
        p.endSector = parseSizeBytes(obj.value(QStringLiteral("end_sector")), &okEnd);
        bool okSize = false;
        p.sizeBytes = parseSizeBytes(obj.value(QStringLiteral("size_bytes")), &okSize);
        p.sizeDisplay = humanSize(p.sizeBytes);
        p.fstype = obj.value(QStringLiteral("fstype")).toString().trimmed();
        p.parttype = obj.value(QStringLiteral("parttype")).toString().trimmed();
        p.partuuid = obj.value(QStringLiteral("partuuid")).toString().trimmed();
        p.uuid = obj.value(QStringLiteral("uuid")).toString().trimmed();
        p.label = obj.value(QStringLiteral("label")).toString().trimmed();
        p.partlabel = obj.value(QStringLiteral("partlabel")).toString().trimmed();
        const QJsonArray mounts = obj.value(QStringLiteral("mountpoints")).toArray();
        for (const QJsonValue &m : mounts) {
            const QString mp = m.toString().trimmed();
            if (!mp.isEmpty()) {
                p.mountpoints.append(mp);
            }
        }
        p.isMounted = obj.value(QStringLiteral("is_mounted")).toBool(!p.mountpoints.isEmpty());
        p.osRole = obj.value(QStringLiteral("os_role")).toString().trimmed();
        p.isProtected = obj.value(QStringLiteral("is_protected")).toBool(false);
        p.protectionReason = obj.value(QStringLiteral("protection_reason")).toString().trimmed();
        p.hasWindowsBootManager = obj.value(QStringLiteral("has_windows_boot_manager")).toBool(false);
        const QJsonValue fsUsedVal = obj.value(QStringLiteral("fsused_bytes"));
        if (!fsUsedVal.isNull() && !fsUsedVal.isUndefined()) {
            bool okUsed = false;
            const qint64 used = parseSizeBytes(fsUsedVal, &okUsed);
            if (okUsed) {
                p.fsUsedBytes = used;
                p.fsUsedDisplay = humanSize(used);
            }
        }
        const QJsonValue fsAvailVal = obj.value(QStringLiteral("fsavail_bytes"));
        if (!fsAvailVal.isNull() && !fsAvailVal.isUndefined()) {
            bool okAvail = false;
            const qint64 avail = parseSizeBytes(fsAvailVal, &okAvail);
            if (okAvail) {
                p.fsAvailBytes = avail;
                p.fsAvailDisplay = humanSize(avail);
            }
        }
        p.containsExistingData = obj.value(QStringLiteral("contains_existing_data")).toBool(false);
        p.existingOsHint = obj.value(QStringLiteral("existing_os_hint")).toString().trimmed();
        return p;
    };

    const QJsonArray disksArr = root.value(QStringLiteral("disks")).toArray();
    for (const QJsonValue &diskVal : disksArr) {
        if (!diskVal.isObject()) {
            continue;
        }
        const QJsonObject obj = diskVal.toObject();
        TopologyDiskEntry disk;
        disk.path = obj.value(QStringLiteral("path")).toString().trimmed();
        if (disk.path.isEmpty()) {
            continue;
        }
        bool sizeOk = false;
        disk.sizeBytes = parseSizeBytes(obj.value(QStringLiteral("size_bytes")), &sizeOk);
        disk.sizeDisplay = humanSize(disk.sizeBytes);
        disk.model = obj.value(QStringLiteral("model")).toString().trimmed();
        if (disk.model.isEmpty()) {
            disk.model = QStringLiteral("Unknown model");
        }
        disk.pttype = obj.value(QStringLiteral("pttype")).toString().trimmed();
        disk.isReadOnly = parseReadOnlyFlag(obj.value(QStringLiteral("is_read_only")));
        disk.isLiveMedium = obj.value(QStringLiteral("is_live_medium")).toBool(false);

        const QJsonArray partsArr = obj.value(QStringLiteral("partitions")).toArray();
        for (const QJsonValue &pVal : partsArr) {
            if (!pVal.isObject()) {
                continue;
            }
            PartitionEntry part = parsePartitionObj(pVal.toObject(), disk.path);
            if (!part.path.isEmpty()) {
                disk.partitions.append(part);
            }
        }

        const QJsonArray freeArr = obj.value(QStringLiteral("free_regions")).toArray();
        for (const QJsonValue &fVal : freeArr) {
            if (!fVal.isObject()) {
                continue;
            }
            const QJsonObject fObj = fVal.toObject();
            FreeRegionEntry region;
            region.diskPath = fObj.value(QStringLiteral("disk_path")).toString().trimmed();
            if (region.diskPath.isEmpty()) {
                region.diskPath = disk.path;
            }
            bool okStart = false;
            region.startSector = parseSizeBytes(fObj.value(QStringLiteral("start_sector")), &okStart);
            bool okEnd = false;
            region.endSector = parseSizeBytes(fObj.value(QStringLiteral("end_sector")), &okEnd);
            bool okSize = false;
            region.sizeBytes = parseSizeBytes(fObj.value(QStringLiteral("size_bytes")), &okSize);
            region.sizeDisplay = humanSize(region.sizeBytes);
            region.usableForInstall = fObj.value(QStringLiteral("usable_for_install"))
                                          .toBool(region.sizeBytes >= kMinimumDiskBytes);
            disk.freeRegions.append(region);
        }

        result.disks.append(disk);
    }

    const QJsonArray efiArr = root.value(QStringLiteral("efi_partitions")).toArray();
    for (const QJsonValue &eVal : efiArr) {
        if (!eVal.isObject()) {
            continue;
        }
        PartitionEntry efi = parsePartitionObj(eVal.toObject(), QString());
        if (!efi.path.isEmpty()) {
            result.efiPartitions.append(efi);
        }
    }

    std::sort(result.disks.begin(), result.disks.end(), [](const TopologyDiskEntry &a, const TopologyDiskEntry &b) {
        return a.path < b.path;
    });
    std::sort(result.efiPartitions.begin(), result.efiPartitions.end(), [](const PartitionEntry &a, const PartitionEntry &b) {
        return a.path < b.path;
    });

    return result;
}

QString SystemCatalog::detectLiveMediumDisk() {
    const QString sourceOutput = runCommandOutput(
        QStringLiteral("findmnt"),
        {QStringLiteral("-rn"), QStringLiteral("-no"), QStringLiteral("SOURCE"),
         QStringLiteral("/run/archiso/bootmnt")},
        2000);
    if (sourceOutput.isEmpty()) {
        return {};
    }
    const QString source = sourceOutput.split(QLatin1Char('\n'), Qt::SkipEmptyParts).value(0).trimmed();
    if (source.isEmpty()) {
        return {};
    }

    const QString pknameOutput = runCommandOutput(
        QStringLiteral("lsblk"),
        {QStringLiteral("-no"), QStringLiteral("PKNAME"), source},
        2000);
    const QString pkname = pknameOutput.split(QLatin1Char('\n'), Qt::SkipEmptyParts).value(0).trimmed();
    if (!pkname.isEmpty()) {
        return pkname.startsWith(QLatin1String("/dev/"))
                   ? pkname
                   : QStringLiteral("/dev/%1").arg(pkname);
    }
    return source;
}

bool SystemCatalog::isValidDiskPath(const QString &diskPath) {
    static const QRegularExpression kDeviceRe(
        QStringLiteral("^/dev/(?:sd[a-z]+|vd[a-z]+|xvd[a-z]+|nvme[0-9]+n[0-9]+|mmcblk[0-9]+|loop[0-9]+)$"));
    return kDeviceRe.match(diskPath).hasMatch();
}

bool SystemCatalog::isValidPartitionPath(const QString &partPath) {
    static const QRegularExpression kPartRe(
        QStringLiteral("^/dev/(?:(?:sd|vd|xvd)[a-z]+[0-9]+|(?:nvme[0-9]+n[0-9]+|mmcblk[0-9]+|loop[0-9]+)p[0-9]+)$"));
    return kPartRe.match(partPath).hasMatch();
}

bool SystemCatalog::isValidInstallMode(const QString &mode) {
    return mode == QLatin1String("erase_disk") ||
           mode == QLatin1String("existing_partition") ||
           mode == QLatin1String("manual") ||
           mode == QLatin1String("unallocated") ||
           mode == QLatin1String("alongside");
}

bool SystemCatalog::isValidLocale(const QString &locale, const QSet<QString> &allowedLocales) {
    static const QRegularExpression kLocaleRe(
        QStringLiteral("^(?:C\\.UTF-8|[a-z]{2,3}_[A-Z]{2}\\.UTF-8(?:@[A-Za-z0-9_]+)?)$"));
    if (!kLocaleRe.match(locale).hasMatch()) {
        return false;
    }
    if (!allowedLocales.isEmpty() && !allowedLocales.contains(locale)) {
        return false;
    }
    return true;
}

bool SystemCatalog::isValidDateFormat(const QString &formatId) {
    return formatId == QLatin1String("24h-iso") ||
           formatId == QLatin1String("24h-dmy") ||
           formatId == QLatin1String("12h-mdy");
}

bool SystemCatalog::isValidTimezone(const QString &timezone, const QString &zoneinfoRoot) {
    if (timezone.isEmpty()) {
        return false;
    }
    static const QRegularExpression kTimezoneRe(
        QStringLiteral("^[A-Za-z0-9_+-]+(?:/[A-Za-z0-9_+.-]+)*$"));
    if (!kTimezoneRe.match(timezone).hasMatch()) {
        return false;
    }
    const QStringList parts = timezone.split(QLatin1Char('/'));
    for (const QString &segment : parts) {
        if (segment.isEmpty() || segment == QLatin1String(".") || segment == QLatin1String("..")) {
            return false;
        }
    }

    const QFileInfo rootInfo(zoneinfoRoot);
    const QString canonicalRoot = rootInfo.canonicalFilePath();
    if (canonicalRoot.isEmpty() || !rootInfo.isDir()) {
        return false;
    }

    const QFileInfo zoneInfo(QDir(canonicalRoot).filePath(timezone));
    if (!zoneInfo.exists() || !zoneInfo.isFile()) {
        return false;
    }
    const QString canonicalZone = zoneInfo.canonicalFilePath();
    if (canonicalZone.isEmpty()) {
        return false;
    }
    const QString rootPrefix = canonicalRoot.endsWith(QLatin1Char('/'))
                                   ? canonicalRoot
                                   : (canonicalRoot + QLatin1Char('/'));
    return canonicalZone.startsWith(rootPrefix);
}

bool SystemCatalog::isValidKeyboardLayout(const QString &layout) {
    static const QSet<QString> kLayouts = {
        QStringLiteral("us"), QStringLiteral("vn"), QStringLiteral("gb"), QStringLiteral("de"),
        QStringLiteral("fr"), QStringLiteral("es"), QStringLiteral("it"), QStringLiteral("pt"),
        QStringLiteral("br"), QStringLiteral("ru"), QStringLiteral("cn"), QStringLiteral("jp"),
        QStringLiteral("kr"), QStringLiteral("au"), QStringLiteral("ca"), QStringLiteral("pl"),
        QStringLiteral("nl"), QStringLiteral("se"), QStringLiteral("no"), QStringLiteral("dk"),
        QStringLiteral("fi"), QStringLiteral("ch"),
    };
    return kLayouts.contains(layout);
}

bool SystemCatalog::isValidKeyboardVariant(const QString &variant) {
    if (variant.isEmpty()) {
        return true;
    }
    static const QRegularExpression kVariantRe(QStringLiteral("^[a-z0-9][a-z0-9_-]{0,31}$"));
    return kVariantRe.match(variant).hasMatch();
}

bool SystemCatalog::isValidUsername(const QString &username, QString *reason) {
    static const QRegularExpression kUserRe(QStringLiteral("^[a-z_][a-z0-9_-]{0,31}$"));
    if (username.isEmpty()) {
        if (reason != nullptr) {
            *reason = QStringLiteral("Username is required.");
        }
        return false;
    }
    if (!kUserRe.match(username).hasMatch()) {
        if (reason != nullptr) {
            *reason = QStringLiteral(
                "Username must start with a lowercase letter or underscore and contain only "
                "lowercase letters, digits, underscores, or hyphens (max 32 characters).");
        }
        return false;
    }
    if (reservedUsernames().contains(username)) {
        if (reason != nullptr) {
            *reason = QStringLiteral("'%1' is a reserved system account name.").arg(username);
        }
        return false;
    }
    if (reason != nullptr) {
        reason->clear();
    }
    return true;
}

bool SystemCatalog::isValidFullName(const QString &fullName, QString *reason) {
    const QString trimmed = fullName.trimmed();
    if (trimmed.isEmpty()) {
        if (reason != nullptr) {
            *reason = QStringLiteral("Full name is required.");
        }
        return false;
    }
    if (trimmed.size() > 128) {
        if (reason != nullptr) {
            *reason = QStringLiteral("Full name must be 128 characters or fewer.");
        }
        return false;
    }
    for (const QChar ch : trimmed) {
        if (ch == QLatin1Char(':') || ch == QLatin1Char('\n') || ch == QLatin1Char('\r') || ch.isNull()) {
            if (reason != nullptr) {
                *reason = QStringLiteral("Full name cannot contain ':' or newline characters.");
            }
            return false;
        }
    }
    if (reason != nullptr) {
        reason->clear();
    }
    return true;
}

bool SystemCatalog::isValidHostname(const QString &hostname, QString *reason) {
    static const QRegularExpression kHostRe(QStringLiteral("^[a-z0-9][a-z0-9-]{0,30}$"));
    if (hostname.isEmpty()) {
        if (reason != nullptr) {
            *reason = QStringLiteral("Hostname is required.");
        }
        return false;
    }
    if (!kHostRe.match(hostname).hasMatch()) {
        if (reason != nullptr) {
            *reason = QStringLiteral(
                "Hostname must start with a lowercase letter or digit and contain only "
                "lowercase letters, digits, or hyphens (max 31 characters).");
        }
        return false;
    }
    if (reason != nullptr) {
        reason->clear();
    }
    return true;
}

bool SystemCatalog::isValidPassword(
    const QString &password,
    const QString &confirmPassword,
    QString *reason) {
    if (password.isEmpty()) {
        if (reason != nullptr) {
            *reason = QStringLiteral("Password is required.");
        }
        return false;
    }
    if (password.contains(QLatin1Char('\n')) || password.contains(QLatin1Char('\r'))) {
        if (reason != nullptr) {
            *reason = QStringLiteral("Password cannot contain newline characters.");
        }
        return false;
    }
    if (confirmPassword.isEmpty()) {
        if (reason != nullptr) {
            *reason = QStringLiteral("Please confirm the account password.");
        }
        return false;
    }
    if (password != confirmPassword) {
        if (reason != nullptr) {
            *reason = QStringLiteral("Passwords do not match.");
        }
        return false;
    }
    if (reason != nullptr) {
        reason->clear();
    }
    return true;
}

bool SystemCatalog::isValidFilesystem(const QString &filesystem) {
    return filesystem == QLatin1String("ext4") || filesystem == QLatin1String("btrfs");
}

bool SystemCatalog::isValidPerformanceProfile(const QString &profile) {
    return profile == QLatin1String("Ultra Lite") ||
           profile == QLatin1String("Balanced") ||
           profile == QLatin1String("Cinematic") ||
           profile == QLatin1String("Custom");
}

}  // namespace markinstaller
