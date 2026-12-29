#pragma once

#include <QByteArray>
#include <QDateTime>
#include <QList>
#include <QSet>
#include <QString>
#include <QStringList>

namespace markinstaller {

struct MachineInfo {
    QString osName = QStringLiteral("Mark Linux");
    QString osVersion = QStringLiteral("0.0.3_dev");
    QString osPrettyName = QStringLiteral("Mark Linux 0.0.3_dev");
    QString logoPath;
    bool hasLogo = false;
    QString cpuModel = QStringLiteral("Unknown CPU");
    int cpuThreads = 1;
    qint64 ramBytes = 0;
    QString ramDisplay = QStringLiteral("Unknown");
    QString firmwareMode = QStringLiteral("Legacy BIOS");
    QString recommendedProfile = QStringLiteral("Balanced");
};

struct LocaleEntry {
    QString id;
    QString name;
    QString nativeName;
    QString searchBlob;
};

struct DateFormatEntry {
    QString id;
    QString label;
    QString description;
    QString qtFormat;
};

struct TimezoneEntry {
    QString id;
    QString region;
    QString city;
    QString countryCodes;
    QString countryNames;
    QString comment;
    QString utcOffset;
    QString searchBlob;
};

struct KeyboardVariantEntry {
    QString id;
    QString label;
};

struct KeyboardLayoutEntry {
    QString id;
    QString name;
    QString label;
    QList<KeyboardVariantEntry> variants;
    QString searchBlob;
};

struct DiskEntry {
    QString path;
    qint64 sizeBytes = 0;
    QString sizeDisplay;
    QString model;
};

struct DiskScanResult {
    QList<DiskEntry> disks;
    QString liveMediumDisk;
    int excludedSmallCount = 0;
    int excludedReadOnlyCount = 0;
    bool excludedLiveMedium = false;
    QString error;
};

struct PartitionEntry {
    QString path;
    QString parentDisk;
    int partNumber = 0;
    qint64 startSector = 0;
    qint64 endSector = 0;
    qint64 sizeBytes = 0;
    QString sizeDisplay;
    QString fstype;
    QString parttype;
    QString partuuid;
    QString uuid;
    QString label;
    QString partlabel;
    QStringList mountpoints;
    bool isMounted = false;
    QString osRole;
    bool isProtected = false;
    QString protectionReason;
    bool hasWindowsBootManager = false;
    qint64 fsUsedBytes = -1;
    qint64 fsAvailBytes = -1;
    QString fsUsedDisplay;
    QString fsAvailDisplay;
    bool containsExistingData = false;
    QString existingOsHint;
};

struct FreeRegionEntry {
    QString diskPath;
    qint64 startSector = 0;
    qint64 endSector = 0;
    qint64 sizeBytes = 0;
    QString sizeDisplay;
    bool usableForInstall = false;
};

struct TopologyDiskEntry {
    QString path;
    qint64 sizeBytes = 0;
    QString sizeDisplay;
    QString model;
    QString pttype;
    bool isReadOnly = false;
    bool isLiveMedium = false;
    QList<PartitionEntry> partitions;
    QList<FreeRegionEntry> freeRegions;
};

struct WindowsBootEntry {
    QString espPath;
    QString espDisk;
    QString espUuid;
    QString bootmgfwRelpath;
};

struct StorageTopologyResult {
    QString firmwareMode;
    QString liveMediumDisk;
    bool windowsDetected = false;
    WindowsBootEntry windowsBoot;
    QString shrinkGuidance;
    QList<TopologyDiskEntry> disks;
    QList<PartitionEntry> efiPartitions;
    QString error;
};

class SystemCatalog {
public:
    static constexpr qint64 kMinimumDiskBytes = 20LL * 1024LL * 1024LL * 1024LL;

    static MachineInfo detectMachineInfo(
        const QString &osReleasePath = QStringLiteral("/etc/os-release"),
        const QString &cpuinfoPath = QStringLiteral("/proc/cpuinfo"),
        const QString &meminfoPath = QStringLiteral("/proc/meminfo"),
        const QString &efiPath = QStringLiteral("/sys/firmware/efi"),
        const QString &logoFilePath = QStringLiteral("/usr/share/marklinux/branding/mark-linux-original.jpg"),
        bool probeHardwareCommand = true);

    static QList<LocaleEntry> curatedLocales();
    static QList<LocaleEntry> loadLocales(
        const QString &supportedPath = QStringLiteral("/usr/share/i18n/SUPPORTED"));
    static QList<LocaleEntry> curatedRegionLocales();

    static QList<DateFormatEntry> dateFormats();
    static QString dateFormatLabel(const QString &formatId);
    static QString formatDateTime(const QDateTime &dateTime, const QString &formatId);

    static QList<TimezoneEntry> loadTimezones(
        const QString &zoneinfoRoot = QStringLiteral("/usr/share/zoneinfo"));
    static QStringList quickTimezones();
    static QString formatUtcOffset(int offsetSeconds);
    static QString timezoneUtcOffset(
        const QString &ianaId,
        const QDateTime &referenceUtc = QDateTime::currentDateTimeUtc());

    static QList<KeyboardLayoutEntry> keyboardLayouts();
    static QList<KeyboardVariantEntry> keyboardVariantsForLayout(const QString &layoutId);
    static QString keyboardLayoutLabel(const QString &layoutId);
    static QString keyboardVariantLabel(const QString &layoutId, const QString &variantId);

    static QStringList performanceProfiles();
    static QStringList filesystems();

    static QString humanSize(qint64 bytes);
    static bool isDeviceOrPartitionOf(const QString &diskPath, const QString &candidatePath);
    static DiskScanResult parseLsblkJson(
        const QByteArray &jsonBytes,
        const QString &liveMediumPath = QString());
    static StorageTopologyResult parseStorageTopologyJson(const QByteArray &jsonBytes);
    static QString detectLiveMediumDisk();

    static bool isValidDiskPath(const QString &diskPath);
    static bool isValidPartitionPath(const QString &partPath);
    static bool isValidInstallMode(const QString &mode);
    static bool isValidLocale(
        const QString &locale,
        const QSet<QString> &allowedLocales = {});
    static bool isValidDateFormat(const QString &formatId);
    static bool isValidTimezone(
        const QString &timezone,
        const QString &zoneinfoRoot = QStringLiteral("/usr/share/zoneinfo"));
    static bool isValidKeyboardLayout(const QString &layout);
    static bool isValidKeyboardVariant(const QString &variant);
    static bool isValidUsername(const QString &username, QString *reason = nullptr);
    static bool isValidFullName(const QString &fullName, QString *reason = nullptr);
    static bool isValidHostname(const QString &hostname, QString *reason = nullptr);
    static bool isValidPassword(
        const QString &password,
        const QString &confirmPassword,
        QString *reason = nullptr);
    static bool isValidFilesystem(const QString &filesystem);
    static bool isValidPerformanceProfile(const QString &profile);
};

}  // namespace markinstaller
