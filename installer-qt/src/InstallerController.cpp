#include "InstallerController.h"

#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QRandomGenerator>
#include <QRegularExpression>
#include <QStandardPaths>
#include <QTimeZone>
#include <QUrl>
#include <QVariantMap>

#include <algorithm>
#include <cerrno>
#include <cstring>
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>

namespace markinstaller {

namespace {

void scrubString(QString &secret) {
    for (qsizetype i = 0; i < secret.size(); ++i) {
        secret[i] = QChar(0);
    }
    secret.clear();
}

}  // namespace

InstallerController::InstallerController(bool autoProbeSystem, QObject *parent)
    : QObject(parent), m_autoProbeSystem(autoProbeSystem) {
    m_locales = SystemCatalog::loadLocales();
    m_allowedLocaleIds.reserve(m_locales.size());
    for (const LocaleEntry &entry : m_locales) {
        m_allowedLocaleIds.insert(entry.id);
    }
    m_curatedRegionLocales = SystemCatalog::curatedRegionLocales();
    m_timezones = SystemCatalog::loadTimezones(m_zoneinfoRoot);
    m_keyboardLayouts = SystemCatalog::keyboardLayouts();

    if (autoProbeSystem) {
        m_machineInfo = SystemCatalog::detectMachineInfo();
        m_performanceProfile = m_machineInfo.recommendedProfile;
    }

    rebuildFilteredLocales();
    rebuildFilteredTimezones();
    rebuildFilteredKeyboardLayouts();

    m_clockTimer.setInterval(15000);
    connect(&m_clockTimer, &QTimer::timeout, this, [this]() {
        ++m_clockTick;
        emit clockTickChanged();
        emit timezonePreviewChanged();
    });
    m_clockTimer.start();

    if (autoProbeSystem) {
        scanDisks();
    }
}

InstallerController::~InstallerController() {
    m_clockTimer.stop();
    if (m_scanProcess != nullptr) {
        m_scanProcess->disconnect(this);
        if (m_scanProcess->state() != QProcess::NotRunning) {
            m_scanProcess->kill();
            m_scanProcess->waitForFinished(1000);
        }
        m_scanProcess->deleteLater();
        m_scanProcess = nullptr;
    }
    if (m_installProcess != nullptr) {
        m_installProcess->disconnect(this);
        if (m_installProcess->state() != QProcess::NotRunning) {
            m_installProcess->terminate();
            if (!m_installProcess->waitForFinished(1000)) {
                m_installProcess->kill();
                m_installProcess->waitForFinished(1000);
            }
        }
        m_installProcess->deleteLater();
        m_installProcess = nullptr;
    }
    cleanupConfirmationToken();
    scrubString(m_password);
    scrubString(m_confirmPassword);
}

void InstallerController::emitValidationAndMeta() {
    emit validationChanged();
    emit installMetaChanged();
}

// --- Navigation ------------------------------------------------------------

void InstallerController::setCurrentStep(int step) {
    goToStep(step);
}

QStringList InstallerController::stepTitles() const {
    return {
        QStringLiteral("Welcome"),
        QStringLiteral("Language & Region"),
        QStringLiteral("Timezone"),
        QStringLiteral("Keyboard"),
        QStringLiteral("System Identity"),
        QStringLiteral("Storage & System"),
        QStringLiteral("Review & Install"),
    };
}

bool InstallerController::isStepValid(int stepIndex) const {
    switch (stepIndex) {
    case 0:
        return true;
    case 1:
        return regionValidationError().isEmpty();
    case 2:
        return timezoneValidationError().isEmpty();
    case 3:
        return keyboardValidationError().isEmpty();
    case 4:
        return identityValidationError().isEmpty();
    case 5:
        return storageValidationError().isEmpty();
    case 6:
        return allStepsValid() && eraseConfirmed();
    default:
        return false;
    }
}

bool InstallerController::currentStepValid() const {
    return isStepValid(m_currentStep);
}

bool InstallerController::allStepsValid() const {
    for (int step = 0; step <= 5; ++step) {
        if (!isStepValid(step)) {
            return false;
        }
    }
    return true;
}

QString InstallerController::overallValidationError() const {
    if (!regionValidationError().isEmpty()) {
        return regionValidationError();
    }
    if (!timezoneValidationError().isEmpty()) {
        return timezoneValidationError();
    }
    if (!keyboardValidationError().isEmpty()) {
        return keyboardValidationError();
    }
    if (!identityValidationError().isEmpty()) {
        return identityValidationError();
    }
    if (!storageValidationError().isEmpty()) {
        return storageValidationError();
    }
    return {};
}

QString InstallerController::stepSummary(int stepIndex) const {
    switch (stepIndex) {
    case 0:
        return m_machineInfo.osVersion;
    case 1:
        return m_locale;
    case 2:
        return m_timezone;
    case 3:
        return m_keyboardVariant.isEmpty()
                   ? m_keyboardLayout
                   : QStringLiteral("%1 (%2)").arg(m_keyboardLayout, m_keyboardVariant);
    case 4:
        return m_username.isEmpty() ? QStringLiteral("Not set") : m_username;
    case 5:
        if (m_installMode == QLatin1String("erase_disk")) {
            return m_selectedDiskPath.isEmpty()
                       ? QStringLiteral("No disk selected")
                       : QStringLiteral("%1 (%2)").arg(m_selectedDiskPath, m_filesystem);
        }
        if (isUnallocatedMode()) {
            return (m_selectedFreeSizeBytes > 0 && !m_selectedDiskPath.isEmpty())
                       ? QStringLiteral("Unallocated on %1 (%2)").arg(m_selectedDiskPath, m_filesystem)
                       : QStringLiteral("Select unallocated space");
        }
        return m_selectedRootPartition.isEmpty()
                   ? QStringLiteral("Select root partition")
                   : QStringLiteral("%1 (%2)").arg(m_selectedRootPartition, m_filesystem);
    case 6:
        return eraseConfirmed()
                   ? QStringLiteral("Ready to install")
                   : QStringLiteral("Confirm %1").arg(expectedConfirmationWord());
    default:
        return {};
    }
}

bool InstallerController::canNavigateToStep(int stepIndex) const {
    if (m_installState == QLatin1String("running")) {
        return false;
    }
    if (stepIndex < 0 || stepIndex >= kStepCount) {
        return false;
    }
    if (stepIndex <= m_currentStep) {
        return true;
    }
    for (int step = m_currentStep; step < stepIndex; ++step) {
        if (!isStepValid(step)) {
            return false;
        }
    }
    return true;
}

bool InstallerController::goNext() {
    if (m_installState == QLatin1String("running")) {
        return false;
    }
    if (m_currentStep >= kStepCount - 1) {
        return false;
    }
    if (!isStepValid(m_currentStep)) {
        return false;
    }
    ++m_currentStep;
    emit currentStepChanged();
    emitValidationAndMeta();
    return true;
}

bool InstallerController::goBack() {
    if (m_installState == QLatin1String("running")) {
        return false;
    }
    if (m_currentStep <= 0) {
        return false;
    }
    --m_currentStep;
    emit currentStepChanged();
    emitValidationAndMeta();
    return true;
}

bool InstallerController::goToStep(int stepIndex) {
    if (!canNavigateToStep(stepIndex)) {
        return false;
    }
    if (stepIndex == m_currentStep) {
        return true;
    }
    m_currentStep = stepIndex;
    emit currentStepChanged();
    emitValidationAndMeta();
    return true;
}

// --- Machine & Branding ----------------------------------------------------

QString InstallerController::logoUrl() const {
    if (!m_machineInfo.hasLogo || m_machineInfo.logoPath.isEmpty()) {
        return {};
    }
    return QUrl::fromLocalFile(m_machineInfo.logoPath).toString();
}

// --- Step 1: Language, Region & Date Format --------------------------------

void InstallerController::setLocale(const QString &locale) {
    if (m_locale == locale) {
        return;
    }
    m_locale = locale;
    if (m_regionMatchesLanguage) {
        m_region = locale;
    }
    emit regionSettingsChanged();
    emitValidationAndMeta();
}

void InstallerController::setRegion(const QString &region) {
    if (m_region == region && !m_regionMatchesLanguage) {
        return;
    }
    m_region = region;
    m_regionMatchesLanguage = (m_region == m_locale);
    emit regionSettingsChanged();
    emitValidationAndMeta();
}

void InstallerController::setRegionMatchesLanguage(bool match) {
    if (m_regionMatchesLanguage == match) {
        return;
    }
    m_regionMatchesLanguage = match;
    if (m_regionMatchesLanguage) {
        m_region = m_locale;
    }
    emit regionSettingsChanged();
    emitValidationAndMeta();
}

void InstallerController::setDateFormat(const QString &formatId) {
    if (m_dateFormat == formatId) {
        return;
    }
    m_dateFormat = formatId;
    emit regionSettingsChanged();
    emit timezonePreviewChanged();
    emitValidationAndMeta();
}

QString InstallerController::dateFormatLabel() const {
    return SystemCatalog::dateFormatLabel(m_dateFormat);
}

void InstallerController::setLocaleSearchQuery(const QString &query) {
    if (m_localeSearchQuery == query) {
        return;
    }
    m_localeSearchQuery = query;
    rebuildFilteredLocales();
    emit localeFilterChanged();
}

QVariantList InstallerController::regionChoices() const {
    QVariantList result;
    QSet<QString> seen;

    for (const LocaleEntry &entry : m_curatedRegionLocales) {
        seen.insert(entry.id);
        QVariantMap map;
        map.insert(QStringLiteral("id"), entry.id);
        map.insert(QStringLiteral("name"), entry.name);
        map.insert(QStringLiteral("nativeName"), entry.nativeName);
        result.append(map);
    }

    if (!m_region.isEmpty() && !seen.contains(m_region) &&
        SystemCatalog::isValidLocale(m_region, m_allowedLocaleIds)) {
        QVariantMap map;
        map.insert(QStringLiteral("id"), m_region);
        map.insert(QStringLiteral("name"), m_region);
        map.insert(QStringLiteral("nativeName"), m_region);
        result.append(map);
    }
    return result;
}

QVariantList InstallerController::dateFormats() const {
    QVariantList result;
    const QList<DateFormatEntry> formats = SystemCatalog::dateFormats();
    result.reserve(formats.size());
    for (const DateFormatEntry &entry : formats) {
        QVariantMap map;
        map.insert(QStringLiteral("id"), entry.id);
        map.insert(QStringLiteral("label"), entry.label);
        map.insert(QStringLiteral("description"), entry.description);
        result.append(map);
    }
    return result;
}

QString InstallerController::formatDatePreview(const QString &formatId) const {
    const QDateTime nowUtc = QDateTime::currentDateTimeUtc();
    const QTimeZone tz(m_timezone.toUtf8());
    const QDateTime displayTime = tz.isValid() ? nowUtc.toTimeZone(tz) : QDateTime::currentDateTime();
    return SystemCatalog::formatDateTime(displayTime, formatId);
}

QString InstallerController::regionValidationError() const {
    if (!SystemCatalog::isValidLocale(m_locale, m_allowedLocaleIds)) {
        return QStringLiteral("Select a valid UTF-8 system language/locale.");
    }
    if (!SystemCatalog::isValidLocale(m_region, m_allowedLocaleIds)) {
        return QStringLiteral("Select a valid UTF-8 region/format locale.");
    }
    if (!SystemCatalog::isValidDateFormat(m_dateFormat)) {
        return QStringLiteral("Select a supported date & time format (24h-iso, 24h-dmy, or 12h-mdy).");
    }
    return {};
}

void InstallerController::rebuildFilteredLocales() {
    m_filteredLocales.clear();
    const QString trimmed = m_localeSearchQuery.trimmed().toLower();
    const QStringList tokens = trimmed.split(QRegularExpression(QStringLiteral("\\s+")), Qt::SkipEmptyParts);

    for (const LocaleEntry &entry : m_locales) {
        bool matches = true;
        for (const QString &token : tokens) {
            if (!entry.searchBlob.contains(token)) {
                matches = false;
                break;
            }
        }
        if (matches) {
            QVariantMap map;
            map.insert(QStringLiteral("id"), entry.id);
            map.insert(QStringLiteral("name"), entry.name);
            map.insert(QStringLiteral("nativeName"), entry.nativeName);
            m_filteredLocales.append(map);
        }
    }
}

// --- Step 2: Timezone ------------------------------------------------------

void InstallerController::setTimezone(const QString &timezone) {
    if (m_timezone == timezone) {
        return;
    }
    m_timezone = timezone;
    emit timezoneChanged();
    emit timezonePreviewChanged();
    emitValidationAndMeta();
}

bool InstallerController::timezoneValid() const {
    return SystemCatalog::isValidTimezone(m_timezone, m_zoneinfoRoot);
}

QString InstallerController::timezoneOffset() const {
    if (!timezoneValid()) {
        return QStringLiteral("Invalid");
    }
    return SystemCatalog::timezoneUtcOffset(m_timezone);
}

QString InstallerController::timezoneLocalTime() const {
    if (!timezoneValid()) {
        return QStringLiteral("--");
    }
    const QTimeZone tz(m_timezone.toUtf8());
    if (!tz.isValid()) {
        return QStringLiteral("--");
    }
    const QDateTime local = QDateTime::currentDateTimeUtc().toTimeZone(tz);
    return SystemCatalog::formatDateTime(local, m_dateFormat);
}

QString InstallerController::timezoneValidationError() const {
    if (m_timezone.isEmpty()) {
        return QStringLiteral("A timezone must be selected.");
    }
    if (!timezoneValid()) {
        return QStringLiteral("'%1' is not a valid IANA timezone available on this system.").arg(m_timezone);
    }
    return {};
}

void InstallerController::setTimezoneSearchQuery(const QString &query) {
    if (m_timezoneSearchQuery == query) {
        return;
    }
    m_timezoneSearchQuery = query;
    rebuildFilteredTimezones();
    emit timezoneFilterChanged();
}

QStringList InstallerController::quickTimezones() const {
    return SystemCatalog::quickTimezones();
}

void InstallerController::rebuildFilteredTimezones() {
    m_filteredTimezones.clear();
    const QString trimmed = m_timezoneSearchQuery.trimmed().toLower();
    QString spacedQuery = trimmed;
    spacedQuery.replace(QLatin1Char('_'), QLatin1Char(' '));
    const QStringList tokens = spacedQuery.split(QRegularExpression(QStringLiteral("\\s+")), Qt::SkipEmptyParts);

    struct RankedMatch {
        int rank = 2;
        const TimezoneEntry *entry = nullptr;
    };
    QList<RankedMatch> matches;
    matches.reserve(m_timezones.size());

    for (const TimezoneEntry &entry : m_timezones) {
        if (tokens.isEmpty()) {
            matches.append({2, &entry});
            continue;
        }
        bool allMatch = true;
        for (const QString &token : tokens) {
            if (!entry.searchBlob.contains(token)) {
                allMatch = false;
                break;
            }
        }
        if (!allMatch) {
            continue;
        }
        int rank = 2;
        const QString idLower = entry.id.toLower();
        const QString cityLower = entry.city.toLower();
        const QString countryLower = entry.countryNames.toLower();
        const QStringList codeList = entry.countryCodes.toLower().split(QLatin1Char(','), Qt::SkipEmptyParts);
        if (idLower == trimmed || codeList.contains(trimmed) || cityLower == spacedQuery) {
            rank = 0;
        } else if (idLower.startsWith(trimmed) || cityLower.startsWith(spacedQuery) ||
                   countryLower.startsWith(spacedQuery)) {
            rank = 1;
        }
        matches.append({rank, &entry});
    }

    if (!tokens.isEmpty()) {
        std::stable_sort(matches.begin(), matches.end(), [](const RankedMatch &a, const RankedMatch &b) {
            return a.rank < b.rank;
        });
    }

    m_filteredTimezones.reserve(matches.size());
    for (const RankedMatch &m : matches) {
        QVariantMap map;
        map.insert(QStringLiteral("id"), m.entry->id);
        map.insert(QStringLiteral("region"), m.entry->region);
        map.insert(QStringLiteral("city"), m.entry->city);
        map.insert(QStringLiteral("countryCodes"), m.entry->countryCodes);
        map.insert(QStringLiteral("countryNames"), m.entry->countryNames);
        map.insert(QStringLiteral("comment"), m.entry->comment);
        map.insert(QStringLiteral("utcOffset"), m.entry->utcOffset);
        m_filteredTimezones.append(map);
    }
}

// --- Step 3: Keyboard ------------------------------------------------------

void InstallerController::setKeyboardLayout(const QString &layout) {
    if (m_keyboardLayout == layout) {
        return;
    }
    m_keyboardLayout = layout;
    if (!m_keyboardVariant.isEmpty()) {
        const QList<KeyboardVariantEntry> variants = SystemCatalog::keyboardVariantsForLayout(layout);
        const bool keep = std::any_of(variants.cbegin(), variants.cend(), [this](const KeyboardVariantEntry &v) {
            return v.id == m_keyboardVariant;
        });
        if (!keep) {
            m_keyboardVariant.clear();
        }
    }
    emit keyboardChanged();
    emitValidationAndMeta();
}

QString InstallerController::keyboardLayoutLabel() const {
    return SystemCatalog::keyboardLayoutLabel(m_keyboardLayout);
}

void InstallerController::setKeyboardVariant(const QString &variant) {
    if (m_keyboardVariant == variant) {
        return;
    }
    m_keyboardVariant = variant;
    emit keyboardChanged();
    emitValidationAndMeta();
}

QString InstallerController::keyboardVariantLabel() const {
    return SystemCatalog::keyboardVariantLabel(m_keyboardLayout, m_keyboardVariant);
}

void InstallerController::setKeyboardSearchQuery(const QString &query) {
    if (m_keyboardSearchQuery == query) {
        return;
    }
    m_keyboardSearchQuery = query;
    rebuildFilteredKeyboardLayouts();
    emit keyboardFilterChanged();
}

QVariantList InstallerController::availableKeyboardVariants() const {
    QVariantList result;
    const QList<KeyboardVariantEntry> variants = SystemCatalog::keyboardVariantsForLayout(m_keyboardLayout);
    result.reserve(variants.size());
    for (const KeyboardVariantEntry &v : variants) {
        QVariantMap map;
        map.insert(QStringLiteral("id"), v.id);
        map.insert(QStringLiteral("label"), v.label);
        result.append(map);
    }
    return result;
}

QString InstallerController::keyboardValidationError() const {
    if (!SystemCatalog::isValidKeyboardLayout(m_keyboardLayout)) {
        return QStringLiteral("Keyboard layout '%1' is not supported.").arg(m_keyboardLayout);
    }
    if (!SystemCatalog::isValidKeyboardVariant(m_keyboardVariant)) {
        return QStringLiteral("Keyboard variant '%1' contains invalid characters.").arg(m_keyboardVariant);
    }
    return {};
}

void InstallerController::rebuildFilteredKeyboardLayouts() {
    m_filteredKeyboardLayouts.clear();
    const QString trimmed = m_keyboardSearchQuery.trimmed().toLower();
    const QStringList tokens = trimmed.split(QRegularExpression(QStringLiteral("\\s+")), Qt::SkipEmptyParts);

    for (const KeyboardLayoutEntry &entry : m_keyboardLayouts) {
        bool matches = true;
        for (const QString &token : tokens) {
            if (!entry.searchBlob.contains(token)) {
                matches = false;
                break;
            }
        }
        if (matches) {
            QVariantMap map;
            map.insert(QStringLiteral("id"), entry.id);
            map.insert(QStringLiteral("name"), entry.name);
            map.insert(QStringLiteral("label"), entry.label);
            m_filteredKeyboardLayouts.append(map);
        }
    }
}

// --- Step 4: Identity ------------------------------------------------------

void InstallerController::setFullName(const QString &fullName) {
    if (m_fullName == fullName) {
        return;
    }
    m_fullName = fullName;
    emit identityChanged();
    emitValidationAndMeta();
}

void InstallerController::setUsername(const QString &username) {
    if (m_username == username) {
        return;
    }
    m_username = username;
    emit identityChanged();
    emitValidationAndMeta();
}

void InstallerController::setHostname(const QString &hostname) {
    if (m_hostname == hostname) {
        return;
    }
    m_hostname = hostname;
    emit identityChanged();
    emitValidationAndMeta();
}

void InstallerController::setPassword(const QString &password) {
    if (m_password == password) {
        return;
    }
    m_password = password;
    emit identityChanged();
    emitValidationAndMeta();
}

void InstallerController::setConfirmPassword(const QString &confirmPassword) {
    if (m_confirmPassword == confirmPassword) {
        return;
    }
    m_confirmPassword = confirmPassword;
    emit identityChanged();
    emitValidationAndMeta();
}

QString InstallerController::fullNameError() const {
    QString reason;
    SystemCatalog::isValidFullName(m_fullName, &reason);
    return reason;
}

QString InstallerController::usernameError() const {
    QString reason;
    SystemCatalog::isValidUsername(m_username, &reason);
    return reason;
}

QString InstallerController::hostnameError() const {
    QString reason;
    SystemCatalog::isValidHostname(m_hostname, &reason);
    return reason;
}

QString InstallerController::passwordError() const {
    QString reason;
    SystemCatalog::isValidPassword(m_password, m_confirmPassword, &reason);
    return reason;
}

QString InstallerController::identityValidationError() const {
    QString reason;
    if (!SystemCatalog::isValidFullName(m_fullName, &reason)) {
        return reason;
    }
    if (!SystemCatalog::isValidUsername(m_username, &reason)) {
        return reason;
    }
    if (!SystemCatalog::isValidHostname(m_hostname, &reason)) {
        return reason;
    }
    if (!SystemCatalog::isValidPassword(m_password, m_confirmPassword, &reason)) {
        return reason;
    }
    return {};
}

// --- Step 5: Storage & System ----------------------------------------------

QString InstallerController::selectedDiskSizeDisplay() const {
    if (m_selectedDiskPath.isEmpty() || m_selectedDiskSizeBytes <= 0) {
        return {};
    }
    return SystemCatalog::humanSize(m_selectedDiskSizeBytes);
}

void InstallerController::setFilesystem(const QString &filesystem) {
    if (m_filesystem == filesystem) {
        return;
    }
    m_filesystem = filesystem;
    emit storageChanged();
    emitValidationAndMeta();
}

void InstallerController::setIncludeSwap(bool includeSwap) {
    if (m_includeSwap == includeSwap) {
        return;
    }
    m_includeSwap = includeSwap;
    emit storageChanged();
    emitValidationAndMeta();
}

void InstallerController::setPerformanceProfile(const QString &profile) {
    if (m_performanceProfile == profile) {
        return;
    }
    m_performanceProfile = profile;
    emit storageChanged();
    emitValidationAndMeta();
}

QStringList InstallerController::availableFilesystems() const {
    return SystemCatalog::filesystems();
}

QStringList InstallerController::availablePerformanceProfiles() const {
    return SystemCatalog::performanceProfiles();
}

bool InstallerController::isSelectedDiskEligible() const {
    if (m_selectedDiskPath.isEmpty()) {
        return false;
    }
    for (const DiskEntry &disk : m_availableDisks) {
        if (disk.path == m_selectedDiskPath &&
            disk.sizeBytes >= SystemCatalog::kMinimumDiskBytes &&
            SystemCatalog::isValidDiskPath(disk.path)) {
            return true;
        }
    }
    return false;
}

bool InstallerController::isUefiFirmware() const {
    return m_machineInfo.firmwareMode.compare(QLatin1String("UEFI"), Qt::CaseInsensitive) == 0;
}

bool InstallerController::isUnallocatedMode() const {
    return m_installMode == QLatin1String("unallocated") ||
           m_installMode == QLatin1String("alongside");
}

QVariantMap InstallerController::partitionEntryToVariantMap(const PartitionEntry &p) {
    QVariantMap map;
    map.insert(QStringLiteral("path"), p.path);
    map.insert(QStringLiteral("parentDisk"), p.parentDisk);
    map.insert(QStringLiteral("partNumber"), p.partNumber);
    map.insert(QStringLiteral("startSector"), p.startSector);
    map.insert(QStringLiteral("endSector"), p.endSector);
    map.insert(QStringLiteral("sizeBytes"), p.sizeBytes);
    map.insert(QStringLiteral("sizeDisplay"), p.sizeDisplay);
    map.insert(QStringLiteral("fsUsedBytes"), p.fsUsedBytes);
    map.insert(QStringLiteral("fsAvailBytes"), p.fsAvailBytes);
    map.insert(QStringLiteral("fsUsedDisplay"), p.fsUsedDisplay);
    map.insert(QStringLiteral("fsAvailDisplay"), p.fsAvailDisplay);
    map.insert(QStringLiteral("fstype"), p.fstype);
    map.insert(QStringLiteral("parttype"), p.parttype);
    map.insert(QStringLiteral("partuuid"), p.partuuid);
    map.insert(QStringLiteral("uuid"), p.uuid);
    map.insert(QStringLiteral("label"), p.label);
    map.insert(QStringLiteral("partlabel"), p.partlabel);
    map.insert(QStringLiteral("mountpoints"), p.mountpoints);
    const QString joinedMounts = p.mountpoints.join(QStringLiteral(", "));
    map.insert(QStringLiteral("mountDisplay"), joinedMounts);
    map.insert(QStringLiteral("mountpointsDisplay"), joinedMounts);
    map.insert(QStringLiteral("isMounted"), p.isMounted);
    map.insert(QStringLiteral("osRole"), p.osRole);
    map.insert(QStringLiteral("existingOsHint"), p.existingOsHint);
    map.insert(QStringLiteral("containsExistingData"), p.containsExistingData);
    map.insert(QStringLiteral("isProtected"), p.isProtected);
    map.insert(QStringLiteral("protectionReason"), p.protectionReason);
    map.insert(QStringLiteral("hasWindowsBootManager"), p.hasWindowsBootManager);
    map.insert(QStringLiteral("eligibleForRoot"),
               !p.isProtected && !p.isMounted && p.osRole != QLatin1String("efi") &&
                   p.sizeBytes >= SystemCatalog::kMinimumDiskBytes);
    map.insert(QStringLiteral("eligibleForHome"),
               !p.isProtected && !p.isMounted && p.osRole != QLatin1String("efi"));
    return map;
}

const PartitionEntry *InstallerController::findPartitionByPath(const QString &path) const {
    if (path.isEmpty()) {
        return nullptr;
    }
    for (const PartitionEntry &part : m_allPartitions) {
        if (part.path == path) {
            return &part;
        }
    }
    return nullptr;
}

const PartitionEntry *InstallerController::findEfiPartitionByPath(const QString &path) const {
    if (path.isEmpty()) {
        return nullptr;
    }
    for (const PartitionEntry &efi : m_efiPartitions) {
        if (efi.path == path) {
            return &efi;
        }
    }
    return nullptr;
}

const FreeRegionEntry *InstallerController::findSelectedFreeRegion() const {
    if (m_selectedDiskPath.isEmpty() || m_selectedFreeStartSector < 0 || m_selectedFreeSizeBytes <= 0) {
        return nullptr;
    }
    for (const FreeRegionEntry &region : m_allFreeRegions) {
        if (region.diskPath == m_selectedDiskPath &&
            region.startSector == m_selectedFreeStartSector &&
            region.sizeBytes == m_selectedFreeSizeBytes) {
            return &region;
        }
    }
    return nullptr;
}

void InstallerController::syncSelectedDiskMetadata(const QString &diskPath) {
    m_selectedDiskPath = diskPath;
    m_selectedDiskSizeBytes = 0;
    m_selectedDiskModel.clear();
    for (const TopologyDiskEntry &disk : m_topologyDisks) {
        if (disk.path == diskPath) {
            m_selectedDiskSizeBytes = disk.sizeBytes;
            m_selectedDiskModel = disk.model;
            return;
        }
    }
    for (const DiskEntry &disk : m_availableDisks) {
        if (disk.path == diskPath) {
            m_selectedDiskSizeBytes = disk.sizeBytes;
            m_selectedDiskModel = disk.model;
            return;
        }
    }
}

QString InstallerController::storageValidationError() const {
    if (!SystemCatalog::isValidInstallMode(m_installMode)) {
        return QStringLiteral("Installation mode '%1' is not supported.").arg(m_installMode);
    }

    if (m_installMode == QLatin1String("erase_disk")) {
        if (m_selectedDiskPath.isEmpty()) {
            return QStringLiteral("Explicitly select a target whole disk (>= 20 GiB) to continue.");
        }
        if (!isSelectedDiskEligible()) {
            return QStringLiteral("Selected target disk '%1' is not available or not eligible.").arg(m_selectedDiskPath);
        }
    } else if (isUnallocatedMode()) {
        if (!isUefiFirmware()) {
            return QStringLiteral("Unallocated-space installation requires UEFI firmware mode.");
        }
        bool hasUsableFreeRegion = false;
        for (const FreeRegionEntry &region : m_allFreeRegions) {
            if (region.usableForInstall && region.sizeBytes >= SystemCatalog::kMinimumDiskBytes) {
                hasUsableFreeRegion = true;
                break;
            }
        }
        if (!hasUsableFreeRegion) {
            return m_shrinkGuidance.isEmpty()
                       ? QStringLiteral(
                             "No unallocated space >= 20 GiB found. Prepare at least 20 GiB of unallocated GPT space "
                             "using a partition manager (such as GParted or your existing OS disk manager), "
                             "or select an existing dedicated partition.")
                       : m_shrinkGuidance;
        }
        const FreeRegionEntry *selectedRegion = findSelectedFreeRegion();
        if (selectedRegion == nullptr ||
            !selectedRegion->usableForInstall ||
            selectedRegion->sizeBytes < SystemCatalog::kMinimumDiskBytes) {
            return QStringLiteral("Select an unallocated space region (>= 20 GiB) to continue.");
        }
        if (m_efiPartitions.isEmpty()) {
            return QStringLiteral("No FAT32 EFI System Partition found for UEFI boot.");
        }
        if (m_selectedEfiPartition.isEmpty()) {
            return QStringLiteral("Select an EFI System Partition (/boot/efi) to continue.");
        }
        const PartitionEntry *efi = findEfiPartitionByPath(m_selectedEfiPartition);
        if (efi == nullptr || !SystemCatalog::isValidPartitionPath(efi->path)) {
            return QStringLiteral("Selected EFI System Partition '%1' is not valid.").arg(m_selectedEfiPartition);
        }
    } else if (m_installMode == QLatin1String("existing_partition") ||
               m_installMode == QLatin1String("manual")) {
        if (!isUefiFirmware()) {
            return QStringLiteral("Partition-based installation requires UEFI firmware mode.");
        }
        if (m_selectedRootPartition.isEmpty()) {
            return QStringLiteral("Select a target root (/) partition (>= 20 GiB) to continue.");
        }
        const PartitionEntry *rootPart = findPartitionByPath(m_selectedRootPartition);
        if (rootPart == nullptr || !SystemCatalog::isValidPartitionPath(rootPart->path)) {
            return QStringLiteral("Selected root partition '%1' is not available.").arg(m_selectedRootPartition);
        }
        if (rootPart->isProtected || rootPart->osRole == QLatin1String("efi")) {
            return rootPart->protectionReason.isEmpty()
                       ? QStringLiteral("Partition '%1' is protected and cannot be formatted.").arg(rootPart->path)
                       : rootPart->protectionReason;
        }
        if (rootPart->isMounted) {
            return QStringLiteral("Partition '%1' is currently mounted and cannot be formatted.").arg(rootPart->path);
        }
        if (rootPart->sizeBytes < SystemCatalog::kMinimumDiskBytes) {
            return QStringLiteral("Partition '%1' is smaller than the 20 GiB minimum for root (/).").arg(rootPart->path);
        }
        if (m_efiPartitions.isEmpty()) {
            return QStringLiteral("No FAT32 EFI System Partition found for UEFI boot.");
        }
        if (m_selectedEfiPartition.isEmpty()) {
            return QStringLiteral("Select an EFI System Partition (/boot/efi) to continue.");
        }
        const PartitionEntry *efi = findEfiPartitionByPath(m_selectedEfiPartition);
        if (efi == nullptr || !SystemCatalog::isValidPartitionPath(efi->path)) {
            return QStringLiteral("Selected EFI System Partition '%1' is not valid.").arg(m_selectedEfiPartition);
        }
        if (efi->path == rootPart->path) {
            return QStringLiteral("Root (/) and EFI (/boot/efi) partitions must be distinct.");
        }
        if (m_installMode == QLatin1String("manual") && !m_selectedHomePartition.isEmpty()) {
            const PartitionEntry *homePart = findPartitionByPath(m_selectedHomePartition);
            if (homePart == nullptr || !SystemCatalog::isValidPartitionPath(homePart->path)) {
                return QStringLiteral("Selected /home partition '%1' is not available.").arg(m_selectedHomePartition);
            }
            if (homePart->isProtected || homePart->osRole == QLatin1String("efi")) {
                return homePart->protectionReason.isEmpty()
                           ? QStringLiteral("Partition '%1' is protected and cannot be used for /home.").arg(homePart->path)
                           : homePart->protectionReason;
            }
            if (homePart->isMounted) {
                return QStringLiteral("Partition '%1' is currently mounted and cannot be used for /home.").arg(homePart->path);
            }
            if (homePart->path == rootPart->path || homePart->path == efi->path) {
                return QStringLiteral("/home partition must be distinct from root (/) and EFI (/boot/efi).");
            }
            if (!m_formatHome) {
                const QString homeFs = homePart->fstype.trimmed().toLower();
                if (homeFs.isEmpty() || homeFs == QLatin1String("swap")) {
                    return QStringLiteral(
                               "Partition '%1' is %2 and cannot be mounted as /home without formatting. "
                               "Enable 'Format /home' or choose a formatted partition.")
                        .arg(
                            homePart->path,
                            homeFs.isEmpty() ? QStringLiteral("unformatted")
                                             : QStringLiteral("a swap partition"));
                }
            }
        }
    }

    if (!SystemCatalog::isValidFilesystem(m_filesystem)) {
        return QStringLiteral("Filesystem must be ext4 or btrfs.");
    }
    if (!SystemCatalog::isValidPerformanceProfile(m_performanceProfile)) {
        return QStringLiteral("Performance profile '%1' is not supported.").arg(m_performanceProfile);
    }
    return {};
}

void InstallerController::scanDisks() {
    if (m_scanningDisks) {
        return;
    }

    m_scanningDisks = true;
    m_diskScanError.clear();
    emit storageChanged();

    const QString liveDisk = SystemCatalog::detectLiveMediumDisk();

    QString directProgram;
    QStringList directArgs;
    bool usingSystemMarkInstall = false;

    const QString envOverride = qEnvironmentVariable("MARK_INSTALL_BIN").trimmed();
    if (!envOverride.isEmpty()) {
        const QFileInfo overrideInfo(envOverride);
        if (overrideInfo.exists() && overrideInfo.isExecutable()) {
            directProgram = overrideInfo.absoluteFilePath();
            directArgs << QStringLiteral("--inspect-storage");
        }
    }

    if (directProgram.isEmpty()) {
        const QFileInfo markInstallBin(QStringLiteral("/usr/local/bin/mark-install"));
        const QFileInfo installPyFile(QStringLiteral("/usr/share/marklinux/installer/install.py"));
        if (markInstallBin.exists() && markInstallBin.isExecutable()) {
            directProgram = markInstallBin.absoluteFilePath();
            directArgs << QStringLiteral("--inspect-storage");
            usingSystemMarkInstall = true;
        } else if (installPyFile.exists() && installPyFile.isFile()) {
            directProgram = QStringLiteral("/usr/bin/python3");
            directArgs << installPyFile.absoluteFilePath() << QStringLiteral("--inspect-storage");
        }
    }

    if (directProgram.isEmpty()) {
        startLsblkFallbackScan(
            liveDisk,
            QStringLiteral("Storage topology backend unavailable; showing whole-disk lsblk scan only."));
        return;
    }

    if (usingSystemMarkInstall && ::geteuid() != 0) {
        const QString pkexecPath = QStandardPaths::findExecutable(QStringLiteral("pkexec"));
        if (!pkexecPath.isEmpty()) {
            QStringList pkexecArgs;
            pkexecArgs << directProgram << directArgs;
            runStorageInspectProcess(liveDisk, pkexecPath, pkexecArgs, directProgram, directArgs);
            return;
        }
    }

    runStorageInspectProcess(liveDisk, directProgram, directArgs, QString(), QStringList());
}

void InstallerController::runStorageInspectProcess(
    const QString &liveDisk,
    const QString &program,
    const QStringList &args,
    const QString &fallbackProgram,
    const QStringList &fallbackArgs) {
    m_scanProcess = new QProcess(this);
    connect(
        m_scanProcess,
        &QProcess::errorOccurred,
        this,
        [this, liveDisk, fallbackProgram, fallbackArgs](QProcess::ProcessError error) {
            if (error == QProcess::FailedToStart && m_scanProcess != nullptr) {
                m_scanProcess->deleteLater();
                m_scanProcess = nullptr;
                if (!fallbackProgram.isEmpty()) {
                    runStorageInspectProcess(liveDisk, fallbackProgram, fallbackArgs, QString(), QStringList());
                } else {
                    startLsblkFallbackScan(
                        liveDisk,
                        QStringLiteral(
                            "Storage topology inspection failed to start; fell back to whole-disk lsblk scan. "
                            "Partition and EFI details may be incomplete."));
                }
            }
        });
    connect(
        m_scanProcess,
        &QProcess::finished,
        this,
        [this, liveDisk, fallbackProgram, fallbackArgs](int exitCode, QProcess::ExitStatus exitStatus) {
            QProcess *proc = m_scanProcess;
            m_scanProcess = nullptr;

            QByteArray stdoutData;
            QByteArray stderrData;
            if (proc != nullptr) {
                stdoutData = proc->readAllStandardOutput();
                stderrData = proc->readAllStandardError();
                proc->deleteLater();
            }

            QString parseError;
            if (exitStatus == QProcess::NormalExit && exitCode == 0 && !stdoutData.trimmed().isEmpty()) {
                const StorageTopologyResult topology = SystemCatalog::parseStorageTopologyJson(stdoutData);
                if (topology.error.isEmpty()) {
                    m_scanningDisks = false;
                    applyStorageTopologyResult(topology);
                    return;
                }
                parseError = topology.error;
            }

            if (!fallbackProgram.isEmpty()) {
                runStorageInspectProcess(liveDisk, fallbackProgram, fallbackArgs, QString(), QStringList());
                return;
            }

            const QString stderrDetail = QString::fromUtf8(stderrData).trimmed();
            QString reason = !parseError.isEmpty()
                                 ? parseError
                                 : (!stderrDetail.isEmpty()
                                        ? stderrDetail
                                        : QStringLiteral("exit status %1").arg(exitCode));
            startLsblkFallbackScan(
                liveDisk,
                QStringLiteral(
                    "Storage topology inspection failed (%1); fell back to whole-disk lsblk scan. "
                    "Partition and EFI details may be incomplete.")
                    .arg(reason));
        });

    m_scanProcess->start(program, args);
}

void InstallerController::startLsblkFallbackScan(const QString &liveDisk, const QString &fallbackWarning) {
    m_scanProcess = new QProcess(this);
    connect(m_scanProcess, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart && m_scanProcess != nullptr) {
            DiskScanResult failed;
            failed.error = QStringLiteral("Unable to execute lsblk to detect storage devices.");
            m_scanningDisks = false;
            m_scanProcess->deleteLater();
            m_scanProcess = nullptr;
            applyDiskScanResult(failed);
        }
    });
    connect(
        m_scanProcess,
        &QProcess::finished,
        this,
        [this, liveDisk, fallbackWarning](int exitCode, QProcess::ExitStatus exitStatus) {
            QProcess *proc = m_scanProcess;
            m_scanProcess = nullptr;
            m_scanningDisks = false;

            DiskScanResult result;
            result.liveMediumDisk = liveDisk;
            if (proc != nullptr) {
                const QByteArray stdoutData = proc->readAllStandardOutput();
                const QByteArray stderrData = proc->readAllStandardError();
                proc->deleteLater();
                if (exitStatus == QProcess::NormalExit && exitCode == 0) {
                    result = SystemCatalog::parseLsblkJson(stdoutData, liveDisk);
                    if (result.error.isEmpty() && !fallbackWarning.isEmpty()) {
                        result.error = fallbackWarning;
                    }
                } else {
                    const QString detail = QString::fromUtf8(stderrData).trimmed();
                    result.error = detail.isEmpty()
                                       ? QStringLiteral("lsblk failed with exit status %1.").arg(exitCode)
                                       : detail;
                }
            }
            applyDiskScanResult(result);
        });

    m_scanProcess->start(
        QStringLiteral("lsblk"),
        {
            QStringLiteral("--json"),
            QStringLiteral("--bytes"),
            QStringLiteral("--nodeps"),
            QStringLiteral("--output"),
            QStringLiteral("PATH,SIZE,MODEL,TYPE,RO"),
        });
}

void InstallerController::applyStorageTopologyResult(const StorageTopologyResult &result) {
    m_diskScanError = result.error;
    m_liveMediumDisk = result.liveMediumDisk;
    m_windowsDetected = result.windowsDetected;
    m_windowsEspPath = result.windowsBoot.espPath;
    m_windowsEspUuid = result.windowsBoot.espUuid;
    m_windowsBootmgfwRelpath = result.windowsBoot.bootmgfwRelpath;
    m_shrinkGuidance = result.shrinkGuidance;

    bool firmwareChanged = false;
    if (!result.firmwareMode.isEmpty()) {
        const QString normalizedFw =
            result.firmwareMode.compare(QLatin1String("UEFI"), Qt::CaseInsensitive) == 0
                ? QStringLiteral("UEFI")
                : QStringLiteral("Legacy BIOS");
        if (m_machineInfo.firmwareMode != normalizedFw) {
            m_machineInfo.firmwareMode = normalizedFw;
            firmwareChanged = true;
        }
    }

    m_topologyDisks = result.disks;
    m_availableDisks.clear();
    m_allPartitions.clear();
    m_allFreeRegions.clear();
    m_efiPartitions = result.efiPartitions;
    m_excludedLiveMedium = false;
    m_excludedSmallDiskCount = 0;
    m_excludedReadOnlyDiskCount = 0;

    for (const TopologyDiskEntry &disk : result.disks) {
        if (disk.isLiveMedium ||
            (!m_liveMediumDisk.isEmpty() &&
             (SystemCatalog::isDeviceOrPartitionOf(disk.path, m_liveMediumDisk) ||
              SystemCatalog::isDeviceOrPartitionOf(m_liveMediumDisk, disk.path)))) {
            m_excludedLiveMedium = true;
            continue;
        }
        if (disk.isReadOnly) {
            ++m_excludedReadOnlyDiskCount;
            continue;
        }

        const bool isGptDisk = disk.pttype.compare(QLatin1String("gpt"), Qt::CaseInsensitive) == 0;
        if (isGptDisk) {
            for (const PartitionEntry &part : disk.partitions) {
                m_allPartitions.append(part);
            }
            for (const FreeRegionEntry &region : disk.freeRegions) {
                m_allFreeRegions.append(region);
            }
        }

        if (disk.sizeBytes < SystemCatalog::kMinimumDiskBytes) {
            ++m_excludedSmallDiskCount;
            continue;
        }
        if (SystemCatalog::isValidDiskPath(disk.path)) {
            DiskEntry wholeDisk;
            wholeDisk.path = disk.path;
            wholeDisk.sizeBytes = disk.sizeBytes;
            wholeDisk.sizeDisplay = disk.sizeDisplay;
            wholeDisk.model = disk.model;
            m_availableDisks.append(wholeDisk);
        }
    }

    // Preserve valid existing selections; never auto-select disks, root, home, or free regions.
    bool selectionInvalidated = false;
    if (!m_selectedDiskPath.isEmpty()) {
        bool stillPresent = false;
        for (const TopologyDiskEntry &disk : m_topologyDisks) {
            const bool isLive =
                disk.isLiveMedium ||
                (!m_liveMediumDisk.isEmpty() &&
                 (SystemCatalog::isDeviceOrPartitionOf(disk.path, m_liveMediumDisk) ||
                  SystemCatalog::isDeviceOrPartitionOf(m_liveMediumDisk, disk.path)));
            if (disk.path == m_selectedDiskPath && !isLive && !disk.isReadOnly) {
                m_selectedDiskSizeBytes = disk.sizeBytes;
                m_selectedDiskModel = disk.model;
                stillPresent = true;
                break;
            }
        }
        if (!stillPresent) {
            m_selectedDiskPath.clear();
            m_selectedDiskSizeBytes = 0;
            m_selectedDiskModel.clear();
            selectionInvalidated = true;
        }
    }

    if (!m_selectedRootPartition.isEmpty() && findPartitionByPath(m_selectedRootPartition) == nullptr) {
        m_selectedRootPartition.clear();
        selectionInvalidated = true;
        if (m_installMode == QLatin1String("existing_partition") ||
            m_installMode == QLatin1String("manual")) {
            m_selectedDiskPath.clear();
            m_selectedDiskSizeBytes = 0;
            m_selectedDiskModel.clear();
        }
    }
    if (!m_selectedHomePartition.isEmpty() && findPartitionByPath(m_selectedHomePartition) == nullptr) {
        m_selectedHomePartition.clear();
        selectionInvalidated = true;
    }
    if (!m_selectedEfiPartition.isEmpty() && findEfiPartitionByPath(m_selectedEfiPartition) == nullptr) {
        m_selectedEfiPartition.clear();
        selectionInvalidated = true;
    }
    if (m_selectedEfiPartition.isEmpty() && m_efiPartitions.size() == 1) {
        m_selectedEfiPartition = m_efiPartitions.first().path;
    }
    if (m_selectedFreeStartSector >= 0 && findSelectedFreeRegion() == nullptr) {
        m_selectedFreeStartSector = -1;
        m_selectedFreeSizeBytes = 0;
        selectionInvalidated = true;
        if (isUnallocatedMode()) {
            m_selectedDiskPath.clear();
            m_selectedDiskSizeBytes = 0;
            m_selectedDiskModel.clear();
        }
    }
    if (selectionInvalidated) {
        m_eraseConfirmation.clear();
    }

    // Default cleanly to Dedicated OS Partition (Mode A) if any eligible GPT partition exists,
    // else Unallocated Space (Mode C) if any usable free region exists, unless user explicitly set a mode.
    if (!m_installModeExplicitlySet) {
        bool hasEligiblePartition = false;
        for (const PartitionEntry &part : m_allPartitions) {
            if (!part.isProtected && !part.isMounted &&
                part.osRole != QLatin1String("efi") &&
                part.sizeBytes >= SystemCatalog::kMinimumDiskBytes) {
                hasEligiblePartition = true;
                break;
            }
        }
        if (hasEligiblePartition) {
            m_installMode = QStringLiteral("existing_partition");
        } else {
            bool hasUsableFree = false;
            for (const FreeRegionEntry &region : m_allFreeRegions) {
                if (region.usableForInstall && region.sizeBytes >= SystemCatalog::kMinimumDiskBytes) {
                    hasUsableFree = true;
                    break;
                }
            }
            if (hasUsableFree) {
                m_installMode = QStringLiteral("unallocated");
            }
        }
    }

    rebuildDiskVariantList();
    rebuildTopologyVariantLists();
    if (firmwareChanged) {
        emit machineInfoChanged();
    }
    emit storageChanged();
    emitValidationAndMeta();
}

void InstallerController::loadStorageTopologyJsonForTest(const QByteArray &json) {
    applyStorageTopologyResult(SystemCatalog::parseStorageTopologyJson(json));
}

void InstallerController::setInstallMode(const QString &mode) {
    selectInstallMode(mode);
}

bool InstallerController::selectInstallMode(const QString &mode) {
    if (!SystemCatalog::isValidInstallMode(mode)) {
        return false;
    }
    m_installModeExplicitlySet = true;
    if (m_installMode == mode) {
        return true;
    }
    m_installMode = mode;
    m_eraseConfirmation.clear();
    if (m_installMode == QLatin1String("erase_disk")) {
        // Safety invariant: switching into full-disk erase MUST NEVER inherit
        // a physical disk that was implicitly synced from partition/free-space selection.
        m_selectedDiskPath.clear();
        m_selectedDiskSizeBytes = 0;
        m_selectedDiskModel.clear();
        m_selectedFreeStartSector = -1;
        m_selectedFreeSizeBytes = 0;
    } else {
        if (m_selectedEfiPartition.isEmpty() && m_efiPartitions.size() == 1) {
            m_selectedEfiPartition = m_efiPartitions.first().path;
        }
        if ((m_installMode == QLatin1String("existing_partition") ||
             m_installMode == QLatin1String("manual")) &&
            !m_selectedRootPartition.isEmpty()) {
            if (const PartitionEntry *rootPart = findPartitionByPath(m_selectedRootPartition)) {
                if (!rootPart->parentDisk.isEmpty()) {
                    syncSelectedDiskMetadata(rootPart->parentDisk);
                }
            }
        }
    }
    emit storageChanged();
    emitValidationAndMeta();
    return true;
}

bool InstallerController::selectRootPartition(const QString &path) {
    const PartitionEntry *part = findPartitionByPath(path);
    if (part == nullptr || !SystemCatalog::isValidPartitionPath(part->path)) {
        return false;
    }
    if (part->isProtected || part->isMounted || part->osRole == QLatin1String("efi") ||
        part->sizeBytes < SystemCatalog::kMinimumDiskBytes) {
        return false;
    }
    m_selectedRootPartition = part->path;
    if (!part->parentDisk.isEmpty()) {
        syncSelectedDiskMetadata(part->parentDisk);
    }
    if (m_selectedHomePartition == part->path) {
        m_selectedHomePartition.clear();
    }
    emit storageChanged();
    emitValidationAndMeta();
    return true;
}

bool InstallerController::selectEfiPartition(const QString &path) {
    const PartitionEntry *efi = findEfiPartitionByPath(path);
    if (efi == nullptr || !SystemCatalog::isValidPartitionPath(efi->path)) {
        return false;
    }
    if (m_selectedEfiPartition == efi->path) {
        return true;
    }
    m_selectedEfiPartition = efi->path;
    if (m_selectedHomePartition == efi->path) {
        m_selectedHomePartition.clear();
    }
    emit storageChanged();
    emitValidationAndMeta();
    return true;
}

bool InstallerController::selectHomePartition(const QString &path) {
    if (path.isEmpty()) {
        if (!m_selectedHomePartition.isEmpty()) {
            m_selectedHomePartition.clear();
            emit storageChanged();
            emitValidationAndMeta();
        }
        return true;
    }
    const PartitionEntry *part = findPartitionByPath(path);
    if (part == nullptr || !SystemCatalog::isValidPartitionPath(part->path)) {
        return false;
    }
    if (part->isProtected || part->isMounted || part->osRole == QLatin1String("efi")) {
        return false;
    }
    if (part->path == m_selectedRootPartition || part->path == m_selectedEfiPartition) {
        return false;
    }
    m_selectedHomePartition = part->path;
    emit storageChanged();
    emitValidationAndMeta();
    return true;
}

void InstallerController::setFormatHome(bool formatHome) {
    if (m_formatHome == formatHome) {
        return;
    }
    m_formatHome = formatHome;
    emit storageChanged();
    emitValidationAndMeta();
}

bool InstallerController::selectFreeRegion(const QString &diskPath, qint64 startSector, qint64 sizeBytes) {
    for (const FreeRegionEntry &region : m_allFreeRegions) {
        if (region.diskPath == diskPath &&
            region.startSector == startSector &&
            region.sizeBytes == sizeBytes &&
            region.usableForInstall &&
            region.sizeBytes >= SystemCatalog::kMinimumDiskBytes) {
            m_selectedFreeStartSector = region.startSector;
            m_selectedFreeSizeBytes = region.sizeBytes;
            syncSelectedDiskMetadata(region.diskPath);
            emit storageChanged();
            emitValidationAndMeta();
            return true;
        }
    }
    return false;
}

void InstallerController::rebuildTopologyVariantLists() {
    auto freeRegionToMap = [](const FreeRegionEntry &region) -> QVariantMap {
        QVariantMap map;
        map.insert(QStringLiteral("diskPath"), region.diskPath);
        map.insert(QStringLiteral("startSector"), region.startSector);
        map.insert(QStringLiteral("endSector"), region.endSector);
        map.insert(QStringLiteral("sizeBytes"), region.sizeBytes);
        map.insert(QStringLiteral("sizeDisplay"), region.sizeDisplay);
        map.insert(QStringLiteral("usableForInstall"),
                   region.usableForInstall && region.sizeBytes >= SystemCatalog::kMinimumDiskBytes);
        return map;
    };

    m_topologyDisksVariant.clear();
    m_topologyDisksVariant.reserve(m_topologyDisks.size());
    for (const TopologyDiskEntry &disk : m_topologyDisks) {
        if (disk.isLiveMedium || disk.isReadOnly ||
            (!m_liveMediumDisk.isEmpty() &&
             (SystemCatalog::isDeviceOrPartitionOf(disk.path, m_liveMediumDisk) ||
              SystemCatalog::isDeviceOrPartitionOf(m_liveMediumDisk, disk.path)))) {
            continue;
        }
        QVariantMap diskMap;
        diskMap.insert(QStringLiteral("path"), disk.path);
        diskMap.insert(QStringLiteral("model"), disk.model);
        diskMap.insert(QStringLiteral("sizeBytes"), disk.sizeBytes);
        diskMap.insert(QStringLiteral("sizeDisplay"), disk.sizeDisplay);
        diskMap.insert(QStringLiteral("pttype"), disk.pttype);
        const bool isGpt = disk.pttype.compare(QLatin1String("gpt"), Qt::CaseInsensitive) == 0;
        diskMap.insert(QStringLiteral("isGpt"), isGpt);

        QVariantList partList;
        partList.reserve(disk.partitions.size());
        for (const PartitionEntry &part : disk.partitions) {
            partList.append(partitionEntryToVariantMap(part));
        }
        diskMap.insert(QStringLiteral("partitions"), partList);

        QVariantList freeList;
        freeList.reserve(disk.freeRegions.size());
        for (const FreeRegionEntry &region : disk.freeRegions) {
            freeList.append(freeRegionToMap(region));
        }
        diskMap.insert(QStringLiteral("freeRegions"), freeList);

        m_topologyDisksVariant.append(diskMap);
    }

    m_availablePartitionsVariant.clear();
    m_availablePartitionsVariant.reserve(m_allPartitions.size());
    for (const PartitionEntry &part : m_allPartitions) {
        m_availablePartitionsVariant.append(partitionEntryToVariantMap(part));
    }

    m_availableEfiPartitionsVariant.clear();
    m_availableEfiPartitionsVariant.reserve(m_efiPartitions.size());
    for (const PartitionEntry &efi : m_efiPartitions) {
        m_availableEfiPartitionsVariant.append(partitionEntryToVariantMap(efi));
    }

    m_availableFreeRegionsVariant.clear();
    m_availableFreeRegionsVariant.reserve(m_allFreeRegions.size());
    for (const FreeRegionEntry &region : m_allFreeRegions) {
        m_availableFreeRegionsVariant.append(freeRegionToMap(region));
    }
}

QVariantMap InstallerController::selectedRootPartitionInfo() const {
    const PartitionEntry *part = findPartitionByPath(m_selectedRootPartition);
    if (part == nullptr) {
        return {};
    }
    return partitionEntryToVariantMap(*part);
}

QVariantList InstallerController::modifiedPartitions() const {
    QVariantList result;

    auto makeEntry = [](const PartitionEntry &p,
                        const QString &mountPoint,
                        const QString &proposedFs,
                        const QString &action) -> QVariantMap {
        QVariantMap map = partitionEntryToVariantMap(p);
        map.insert(QStringLiteral("mountPoint"), mountPoint);
        map.insert(QStringLiteral("proposedFstype"), proposedFs);
        map.insert(QStringLiteral("action"), action);
        return map;
    };

    if (m_installMode == QLatin1String("erase_disk")) {
        if (m_selectedDiskPath.isEmpty()) {
            return result;
        }
        bool addedPartitions = false;
        for (const TopologyDiskEntry &disk : m_topologyDisks) {
            if (disk.path != m_selectedDiskPath) {
                continue;
            }
            for (const PartitionEntry &part : disk.partitions) {
                result.append(makeEntry(
                    part,
                    QStringLiteral("/"),
                    m_filesystem,
                    QStringLiteral("DESTROYED (whole-disk erase)")));
                addedPartitions = true;
            }
            break;
        }
        if (!addedPartitions) {
            QVariantMap wholeDiskMap;
            wholeDiskMap.insert(QStringLiteral("path"), m_selectedDiskPath);
            wholeDiskMap.insert(QStringLiteral("parentDisk"), m_selectedDiskPath);
            wholeDiskMap.insert(QStringLiteral("partNumber"), 0);
            wholeDiskMap.insert(QStringLiteral("sizeDisplay"), selectedDiskSizeDisplay());
            wholeDiskMap.insert(QStringLiteral("fstype"), QStringLiteral("whole disk"));
            wholeDiskMap.insert(QStringLiteral("proposedFstype"), m_filesystem);
            wholeDiskMap.insert(QStringLiteral("osRole"), QString());
            wholeDiskMap.insert(QStringLiteral("existingOsHint"), QString());
            wholeDiskMap.insert(QStringLiteral("label"), m_selectedDiskModel);
            wholeDiskMap.insert(QStringLiteral("mountPoint"), QStringLiteral("/ + /boot"));
            wholeDiskMap.insert(
                QStringLiteral("action"),
                QStringLiteral("ERASED & REPARTITIONED (%1)").arg(m_filesystem));
            result.append(wholeDiskMap);
        }
        return result;
    }

    if (isUnallocatedMode()) {
        if (const FreeRegionEntry *region = findSelectedFreeRegion()) {
            constexpr qint64 kMinUnallocatedSwapBytes = 24LL * 1024LL * 1024LL * 1024LL;
            const bool createsSwapAndRoot =
                m_includeSwap && region->sizeBytes >= kMinUnallocatedSwapBytes;
            QVariantMap newPartMap;
            newPartMap.insert(
                QStringLiteral("path"),
                QStringLiteral("%1 (unallocated)").arg(region->diskPath));
            newPartMap.insert(QStringLiteral("parentDisk"), region->diskPath);
            newPartMap.insert(QStringLiteral("partNumber"), 0);
            newPartMap.insert(QStringLiteral("sizeDisplay"), region->sizeDisplay);
            newPartMap.insert(QStringLiteral("fstype"), QStringLiteral("unallocated"));
            newPartMap.insert(QStringLiteral("proposedFstype"), m_filesystem);
            newPartMap.insert(QStringLiteral("osRole"), QStringLiteral("unformatted"));
            newPartMap.insert(QStringLiteral("existingOsHint"), QString());
            newPartMap.insert(QStringLiteral("label"), QString());
            newPartMap.insert(
                QStringLiteral("mountPoint"),
                createsSwapAndRoot ? QStringLiteral("/ + swap") : QStringLiteral("/"));
            newPartMap.insert(
                QStringLiteral("action"),
                createsSwapAndRoot
                    ? QStringLiteral("NEW PARTITIONS CREATED (swap + %1 root)").arg(m_filesystem)
                    : QStringLiteral("NEW PARTITION CREATED (%1)").arg(m_filesystem));
            result.append(newPartMap);
        }
        return result;
    }

    if (const PartitionEntry *rootPart = findPartitionByPath(m_selectedRootPartition)) {
        result.append(makeEntry(
            *rootPart,
            QStringLiteral("/"),
            m_filesystem,
            QStringLiteral("WILL BE FORMATTED (%1) for /").arg(m_filesystem)));
    }
    if (m_installMode == QLatin1String("manual") && !m_selectedHomePartition.isEmpty() && m_formatHome) {
        if (const PartitionEntry *homePart = findPartitionByPath(m_selectedHomePartition)) {
            result.append(makeEntry(
                *homePart,
                QStringLiteral("/home"),
                m_filesystem,
                QStringLiteral("WILL BE FORMATTED (%1) for /home").arg(m_filesystem)));
        }
    }
    return result;
}

QVariantList InstallerController::untouchedPartitions() const {
    QVariantList result;

    for (const TopologyDiskEntry &disk : m_topologyDisks) {
        if (disk.isLiveMedium || disk.isReadOnly ||
            (!m_liveMediumDisk.isEmpty() &&
             (SystemCatalog::isDeviceOrPartitionOf(disk.path, m_liveMediumDisk) ||
              SystemCatalog::isDeviceOrPartitionOf(m_liveMediumDisk, disk.path)))) {
            continue;
        }
        for (const PartitionEntry &part : disk.partitions) {
            if (m_installMode == QLatin1String("erase_disk") && disk.path == m_selectedDiskPath) {
                continue;
            }
            if ((m_installMode == QLatin1String("existing_partition") ||
                 m_installMode == QLatin1String("manual")) &&
                part.path == m_selectedRootPartition) {
                continue;
            }
            if (m_installMode == QLatin1String("manual") &&
                part.path == m_selectedHomePartition &&
                m_formatHome) {
                continue;
            }

            QVariantMap map = partitionEntryToVariantMap(part);
            QString mountPoint;
            QString action = QStringLiteral("Untouched");
            if (m_installMode != QLatin1String("erase_disk") && part.path == m_selectedEfiPartition) {
                mountPoint = QStringLiteral("/boot/efi");
                action = QStringLiteral("Mounted at /boot/efi (Preserved \u2014 NOT formatted)");
            } else if (m_installMode == QLatin1String("manual") &&
                       part.path == m_selectedHomePartition && !m_formatHome) {
                mountPoint = QStringLiteral("/home");
                action = QStringLiteral("Mounted at /home (Preserved \u2014 NOT formatted)");
            } else if (part.osRole == QLatin1String("efi")) {
                action = QStringLiteral("EFI System Partition \u2014 Untouched");
            } else if (part.isProtected) {
                action = QStringLiteral("Protected \u2014 Untouched");
            } else if (part.containsExistingData) {
                action = QStringLiteral("Existing Data \u2014 Untouched");
            }
            map.insert(QStringLiteral("mountPoint"), mountPoint);
            map.insert(QStringLiteral("action"), action);
            result.append(map);
        }
    }
    return result;
}

void InstallerController::applyDiskScanResult(const DiskScanResult &result) {
    m_availableDisks = result.disks;
    m_liveMediumDisk = result.liveMediumDisk;
    m_excludedLiveMedium = result.excludedLiveMedium;
    m_excludedSmallDiskCount = result.excludedSmallCount;
    m_excludedReadOnlyDiskCount = result.excludedReadOnlyCount;
    m_diskScanError = result.error;

    // Never auto-select a disk. If a previously selected disk disappeared, clear selection.
    if (!m_selectedDiskPath.isEmpty()) {
        bool stillPresent = false;
        for (const DiskEntry &disk : m_availableDisks) {
            if (disk.path == m_selectedDiskPath) {
                m_selectedDiskSizeBytes = disk.sizeBytes;
                m_selectedDiskModel = disk.model;
                stillPresent = true;
                break;
            }
        }
        if (!stillPresent) {
            m_selectedDiskPath.clear();
            m_selectedDiskSizeBytes = 0;
            m_selectedDiskModel.clear();
        }
    }

    rebuildDiskVariantList();
    emit storageChanged();
    emitValidationAndMeta();
}

void InstallerController::loadDisksFromLsblkJson(
    const QByteArray &jsonBytes,
    const QString &liveMediumPath) {
    applyDiskScanResult(SystemCatalog::parseLsblkJson(jsonBytes, liveMediumPath));
}

bool InstallerController::selectDisk(const QString &diskPath) {
    for (const DiskEntry &disk : m_availableDisks) {
        if (disk.path == diskPath) {
            if (m_selectedDiskPath == disk.path && m_selectedDiskSizeBytes == disk.sizeBytes) {
                return true;
            }
            m_selectedDiskPath = disk.path;
            m_selectedDiskSizeBytes = disk.sizeBytes;
            m_selectedDiskModel = disk.model;
            emit storageChanged();
            emitValidationAndMeta();
            return true;
        }
    }
    return false;
}

void InstallerController::clearDiskSelection() {
    if (m_selectedDiskPath.isEmpty()) {
        return;
    }
    m_selectedDiskPath.clear();
    m_selectedDiskSizeBytes = 0;
    m_selectedDiskModel.clear();
    emit storageChanged();
    emitValidationAndMeta();
}

void InstallerController::rebuildDiskVariantList() {
    m_availableDisksVariant.clear();
    m_availableDisksVariant.reserve(m_availableDisks.size());
    for (const DiskEntry &disk : m_availableDisks) {
        QVariantMap map;
        map.insert(QStringLiteral("path"), disk.path);
        map.insert(QStringLiteral("sizeBytes"), disk.sizeBytes);
        map.insert(QStringLiteral("sizeDisplay"), disk.sizeDisplay);
        map.insert(QStringLiteral("model"), disk.model);
        m_availableDisksVariant.append(map);
    }
}

// --- Step 6: Review, Confirmation & Backend Execution ----------------------

void InstallerController::setEraseConfirmation(const QString &value) {
    if (m_eraseConfirmation == value) {
        return;
    }
    m_eraseConfirmation = value;
    emitValidationAndMeta();
}

QString InstallerController::expectedConfirmationWord() const {
    return m_installMode == QLatin1String("erase_disk")
               ? QStringLiteral("ERASE")
               : QStringLiteral("INSTALL");
}

QString InstallerController::bootloaderSummary() const {
    if (m_installMode == QLatin1String("erase_disk")) {
        return QStringLiteral("GRUB (UEFI + Legacy BIOS dual-mode, 512 MiB FAT32 /boot)");
    }
    const QString efiTarget =
        m_selectedEfiPartition.isEmpty() ? QStringLiteral("selected ESP") : m_selectedEfiPartition;
    if (m_windowsDetected) {
        return QStringLiteral(
                   "MarkLinux UEFI entry on %1 (preserved, NOT formatted) + Windows Boot Manager entry preserved")
            .arg(efiTarget);
    }
    return QStringLiteral("MarkLinux UEFI entry on %1 (EFI System Partition preserved, NOT formatted)").arg(efiTarget);
}

QString InstallerController::destructiveSummaryText() const {
    if (m_installMode == QLatin1String("erase_disk")) {
        if (m_selectedDiskPath.isEmpty()) {
            return QStringLiteral("Select a target disk on the Storage & System step before confirming installation.");
        }
        return QStringLiteral(
                   "All existing partitions and data on %1 (%2, %3) will be permanently destroyed. "
                   "No disk changes happen until you type ERASE and click Erase Disk & Install.")
            .arg(m_selectedDiskPath, selectedDiskSizeDisplay(), m_selectedDiskModel);
    }

    if (isUnallocatedMode()) {
        const QString freeDisplay = SystemCatalog::humanSize(m_selectedFreeSizeBytes);
        const QString efiDisplay = m_selectedEfiPartition.isEmpty() ? QStringLiteral("(none)") : m_selectedEfiPartition;
        return QStringLiteral(
                   "New Mark Linux partition(s) will be created inside %1 of unallocated space on %2 "
                   "formatted as %3. The EFI System Partition (%4) and all existing OS and data partitions "
                   "will remain untouched.")
            .arg(freeDisplay, m_selectedDiskPath, m_filesystem, efiDisplay);
    }

    if (m_installMode == QLatin1String("existing_partition")) {
        const QString efiDisplay = m_selectedEfiPartition.isEmpty() ? QStringLiteral("(none)") : m_selectedEfiPartition;
        return QStringLiteral(
                   "ONLY partition %1 will be formatted as %2 for /. The EFI System Partition (%3) "
                   "and all other OS and data partitions across all disks will remain untouched.")
            .arg(m_selectedRootPartition, m_filesystem, efiDisplay);
    }

    // manual mode
    const QString efiDisplay = m_selectedEfiPartition.isEmpty() ? QStringLiteral("(none)") : m_selectedEfiPartition;
    QString summary = QStringLiteral(
                          "Root partition %1 WILL BE FORMATTED as %2 (/). EFI System Partition %3 will be "
                          "mounted at /boot/efi and NOT formatted. All other unassigned partitions will remain untouched.")
                          .arg(m_selectedRootPartition, m_filesystem, efiDisplay);
    if (!m_selectedHomePartition.isEmpty()) {
        summary.append(
            m_formatHome
                ? QStringLiteral(" Home partition %1 WILL BE FORMATTED and mounted at /home.").arg(m_selectedHomePartition)
                : QStringLiteral(" Home partition %1 will be mounted at /home (preserved, NOT formatted).")
                      .arg(m_selectedHomePartition));
    }
    return summary;
}

QString InstallerController::installTargetSummary() const {
    if (m_installMode == QLatin1String("erase_disk")) {
        return m_selectedDiskPath.isEmpty()
                   ? QStringLiteral("target disk")
                   : m_selectedDiskPath;
    }
    if (isUnallocatedMode()) {
        return m_selectedDiskPath.isEmpty()
                   ? QStringLiteral("unallocated space")
                   : QStringLiteral("unallocated space on %1").arg(m_selectedDiskPath);
    }
    if (!m_selectedRootPartition.isEmpty()) {
        if (m_installMode == QLatin1String("manual") && !m_selectedHomePartition.isEmpty()) {
            return QStringLiteral("%1 (/), %2 (/home)")
                .arg(m_selectedRootPartition, m_selectedHomePartition);
        }
        return m_selectedRootPartition;
    }
    return QStringLiteral("selected partition");
}

bool InstallerController::eraseConfirmed() const {
    if (m_installMode == QLatin1String("erase_disk")) {
        return m_eraseConfirmation == QLatin1String("ERASE");
    }
    const QString trimmed = m_eraseConfirmation.trimmed();
    return trimmed == expectedConfirmationWord() ||
           trimmed == QLatin1String("ERASE");
}

bool InstallerController::canStartInstall() const {
    return allStepsValid() && eraseConfirmed() && m_installState != QLatin1String("running");
}

QStringList InstallerController::buildBackendArguments(const QString &confirmTokenPath) const {
    QStringList args;
    if (m_installMode == QLatin1String("erase_disk")) {
        args << QStringLiteral("--yes")
             << QStringLiteral("--confirm-file") << confirmTokenPath
             << QStringLiteral("--disk") << m_selectedDiskPath
             << QStringLiteral("--disk-size-bytes") << QString::number(m_selectedDiskSizeBytes)
             << QStringLiteral("--user") << m_username
             << QStringLiteral("--full-name") << m_fullName.trimmed()
             << QStringLiteral("--timezone") << m_timezone
             << QStringLiteral("--locale") << m_locale
             << QStringLiteral("--region") << m_region
             << QStringLiteral("--date-format") << m_dateFormat
             << QStringLiteral("--keyboard-layout") << m_keyboardLayout
             << QStringLiteral("--keyboard-variant") << m_keyboardVariant
             << QStringLiteral("--performance-profile") << m_performanceProfile
             << QStringLiteral("--filesystem") << m_filesystem
             << QStringLiteral("--hostname") << m_hostname;
        if (!m_includeSwap) {
            args << QStringLiteral("--no-swap");
        }
        args << QStringLiteral("--password-stdin");
        return args;
    }

    // Partition-based modes: existing_partition, manual, unallocated, alongside
    args << QStringLiteral("--yes")
         << QStringLiteral("--confirm-file") << confirmTokenPath
         << QStringLiteral("--install-mode") << m_installMode
         << QStringLiteral("--disk") << m_selectedDiskPath
         << QStringLiteral("--disk-size-bytes") << QString::number(m_selectedDiskSizeBytes)
         << QStringLiteral("--efi-partition") << m_selectedEfiPartition;

    if (isUnallocatedMode()) {
        args << QStringLiteral("--free-start-sector") << QString::number(m_selectedFreeStartSector);
    } else {
        args << QStringLiteral("--root-partition") << m_selectedRootPartition;
        if (const PartitionEntry *rootPart = findPartitionByPath(m_selectedRootPartition)) {
            if (!rootPart->partuuid.isEmpty()) {
                args << QStringLiteral("--expected-root-partuuid") << rootPart->partuuid;
            }
        }
        if (m_installMode == QLatin1String("manual") && !m_selectedHomePartition.isEmpty()) {
            args << QStringLiteral("--home-partition") << m_selectedHomePartition;
            if (m_formatHome) {
                args << QStringLiteral("--format-home");
            }
        }
    }

    if (const PartitionEntry *efiPart = findEfiPartitionByPath(m_selectedEfiPartition)) {
        if (!efiPart->uuid.isEmpty()) {
            args << QStringLiteral("--expected-efi-uuid") << efiPart->uuid;
        }
    }
    if (m_windowsDetected && !m_windowsEspUuid.isEmpty()) {
        args << QStringLiteral("--windows-esp-uuid") << m_windowsEspUuid;
    }

    args << QStringLiteral("--user") << m_username
         << QStringLiteral("--full-name") << m_fullName.trimmed()
         << QStringLiteral("--timezone") << m_timezone
         << QStringLiteral("--locale") << m_locale
         << QStringLiteral("--region") << m_region
         << QStringLiteral("--date-format") << m_dateFormat
         << QStringLiteral("--keyboard-layout") << m_keyboardLayout
         << QStringLiteral("--keyboard-variant") << m_keyboardVariant
         << QStringLiteral("--performance-profile") << m_performanceProfile
         << QStringLiteral("--filesystem") << m_filesystem
         << QStringLiteral("--hostname") << m_hostname;
    if (!m_includeSwap) {
        args << QStringLiteral("--no-swap");
    }
    args << QStringLiteral("--password-stdin");
    return args;
}

QString InstallerController::createConfirmationToken(QString *errorOut) {
    const QDir dir(m_confirmDir);
    if (!dir.exists()) {
        if (errorOut != nullptr) {
            *errorOut = QStringLiteral("Confirmation directory does not exist: %1").arg(m_confirmDir);
        }
        return {};
    }

    const qint64 pid = static_cast<qint64>(::getpid());
    for (int attempt = 0; attempt < 8; ++attempt) {
        const quint64 nonce = QRandomGenerator::global()->generate64();
        const QString fileName = QStringLiteral("marklinux-installer-confirm-%1-%2.token")
                                     .arg(pid)
                                     .arg(nonce, 16, 16, QLatin1Char('0'));
        const QString fullPath = dir.filePath(fileName);
        const QByteArray nativePath = QFile::encodeName(fullPath);

        const int fd = ::open(
            nativePath.constData(),
            O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW,
            static_cast<mode_t>(0600));
        if (fd < 0) {
            if (errno == EEXIST) {
                continue;
            }
            if (errorOut != nullptr) {
                *errorOut = QStringLiteral("Could not create confirmation token file: %1")
                                .arg(QString::fromLocal8Bit(std::strerror(errno)));
            }
            return {};
        }

        if (::fchmod(fd, static_cast<mode_t>(0600)) != 0) {
            const int savedErr = errno;
            ::close(fd);
            ::unlink(nativePath.constData());
            if (errorOut != nullptr) {
                *errorOut = QStringLiteral("Could not secure confirmation token permissions: %1")
                                .arg(QString::fromLocal8Bit(std::strerror(savedErr)));
            }
            return {};
        }

        const QByteArray tokenPayload = (expectedConfirmationWord() + QLatin1Char('\n')).toUtf8();
        const ssize_t total = static_cast<ssize_t>(tokenPayload.size());
        ssize_t written = 0;
        while (written < total) {
            const ssize_t n = ::write(fd, tokenPayload.constData() + written, static_cast<size_t>(total - written));
            if (n < 0) {
                if (errno == EINTR) {
                    continue;
                }
                const int savedErr = errno;
                ::close(fd);
                ::unlink(nativePath.constData());
                if (errorOut != nullptr) {
                    *errorOut = QStringLiteral("Could not write confirmation token: %1")
                                    .arg(QString::fromLocal8Bit(std::strerror(savedErr)));
                }
                return {};
            }
            written += n;
        }

        if (::close(fd) != 0) {
            const int savedErr = errno;
            ::unlink(nativePath.constData());
            if (errorOut != nullptr) {
                *errorOut = QStringLiteral("Could not close confirmation token: %1")
                                .arg(QString::fromLocal8Bit(std::strerror(savedErr)));
            }
            return {};
        }

        return fullPath;
    }

    if (errorOut != nullptr) {
        *errorOut = QStringLiteral("Failed to allocate a unique confirmation token path.");
    }
    return {};
}

void InstallerController::cleanupConfirmationToken() {
    if (!m_activeConfirmToken.isEmpty()) {
        QFile::remove(m_activeConfirmToken);
        m_activeConfirmToken.clear();
    }
    if (!m_activeCancelFile.isEmpty()) {
        QFile::remove(m_activeCancelFile);
        m_activeCancelFile.clear();
    }
}

bool InstallerController::startInstall() {
    if (m_installState == QLatin1String("running")) {
        return false;
    }

    // Re-validate full configuration before creating any token or spawning any process.
    const QString configError = overallValidationError();
    if (!configError.isEmpty()) {
        m_installError = configError;
        emit installProgressChanged();
        return false;
    }
    if (!eraseConfirmed()) {
        m_installError = QStringLiteral("Type %1 exactly to confirm installation.")
                             .arg(expectedConfirmationWord());
        emit installProgressChanged();
        return false;
    }

    QString tokenError;
    const QString tokenPath = createConfirmationToken(&tokenError);
    if (tokenPath.isEmpty()) {
        m_installState = QStringLiteral("failed");
        m_installError = tokenError;
        emit installProgressChanged();
        emitValidationAndMeta();
        return false;
    }

    m_activeConfirmToken = tokenPath;
    m_activeCancelFile = tokenPath + QStringLiteral(".cancel");
    QFile::remove(m_activeCancelFile);
    m_lastConfirmTokenPath = tokenPath;

    QString program;
    QStringList fullArgs;
    QStringList backendArgs = buildBackendArguments(tokenPath);
    backendArgs << QStringLiteral("--cancel-file") << m_activeCancelFile;
    if (!m_customBackendProgram.isEmpty()) {
        program = m_customBackendProgram;
        fullArgs = m_customBackendPrefixArgs;
        fullArgs.append(backendArgs);
    } else if (::geteuid() == 0) {
        program = QStringLiteral("/usr/bin/python3");
        fullArgs.append(QStringLiteral("/usr/share/marklinux/installer/install.py"));
        fullArgs.append(backendArgs);
    } else {
        program = QStringLiteral("/usr/bin/pkexec");
        fullArgs.append(QStringLiteral("/usr/local/bin/mark-install"));
        fullArgs.append(backendArgs);
    }

    const bool wasCancelRequested = m_cancelRequested;
    m_cancelRequested = false;
    m_installState = QStringLiteral("running");
    m_installPercent = 0;
    m_installPhase = QStringLiteral("Preparing installation...");
    m_installLog.clear();
    m_installError.clear();
    m_stdoutBuffer.clear();
    m_stderrBuffer.clear();
    m_lastStderrLine.clear();
    if (wasCancelRequested) {
        emit cancelRequestedChanged();
    }
    emit installProgressChanged();
    emitValidationAndMeta();

    m_installProcess = new QProcess(this);
    connect(m_installProcess, &QProcess::started, this, [this]() {
        if (m_installProcess == nullptr) {
            return;
        }
        QByteArray payload = (m_password + QLatin1Char('\n')).toUtf8();
        m_installProcess->write(payload);
        m_installProcess->closeWriteChannel();
        std::fill(payload.begin(), payload.end(), '\0');
    });
    connect(m_installProcess, &QProcess::readyReadStandardOutput, this, &InstallerController::handleProcessStdout);
    connect(m_installProcess, &QProcess::readyReadStandardError, this, &InstallerController::handleProcessStderr);
    connect(m_installProcess, &QProcess::errorOccurred, this, &InstallerController::handleProcessError);
    connect(m_installProcess, &QProcess::finished, this, &InstallerController::handleProcessFinished);

    m_installProcess->start(program, fullArgs);
    return m_installState != QLatin1String("failed");
}

void InstallerController::cancelInstall() {
    if (m_installState != QLatin1String("running") || m_installProcess == nullptr || m_cancelRequested) {
        return;
    }
    if (m_installProcess->state() == QProcess::NotRunning) {
        return;
    }

    m_cancelRequested = true;
    emit cancelRequestedChanged();

    const QString statusMsg =
        QStringLiteral("Cancellation requested \u2014 waiting for backend cleanup...");
    m_installPhase = statusMsg;
    if (!m_installLog.isEmpty()) {
        m_installLog.append(QLatin1Char('\n'));
    }
    m_installLog.append(statusMsg);
    emit installProgressChanged();

    // Cross-UID cancellation sentinel: when running via pkexec (UID 0),
    // QProcess::terminate() from UID 1000 returns EPERM. Creating the cancel
    // sentinel file lets the privileged backend cleanly terminate its own
    // process group and unmount target mounts.
    if (!m_activeCancelFile.isEmpty()) {
        QFile cancelFlag(m_activeCancelFile);
        if (cancelFlag.open(QIODevice::WriteOnly | QIODevice::Truncate | QIODevice::Text)) {
            cancelFlag.setPermissions(QFileDevice::ReadOwner | QFileDevice::WriteOwner);
            cancelFlag.write("CANCEL\n");
            cancelFlag.flush();
            cancelFlag.close();
        }
    }

    m_installProcess->terminate();
}

void InstallerController::parseBackendOutputLine(const QString &line, bool isStderr) {
    const QString trimmed = line.trimmed();
    if (trimmed.isEmpty()) {
        return;
    }

    if (!m_installLog.isEmpty()) {
        m_installLog.append(QLatin1Char('\n'));
    }
    if (isStderr) {
        m_installLog.append(QStringLiteral("[stderr] "));
        m_lastStderrLine = trimmed;
    }
    m_installLog.append(trimmed);

    static const QRegularExpression kProgressRe(QStringLiteral("^(\\d{1,3})%\\s*(.*)$"));
    const QRegularExpressionMatch match = kProgressRe.match(trimmed);
    if (!isStderr && match.hasMatch()) {
        bool ok = false;
        const int parsedPercent = match.captured(1).toInt(&ok);
        if (ok) {
            m_installPercent = std::clamp(parsedPercent, 0, 100);
        }
        const QString msg = match.captured(2).trimmed();
        if (!msg.isEmpty() && (!msg.startsWith(QLatin1String("ran: ")) || m_installPhase.isEmpty())) {
            m_installPhase = msg;
        }
    }

    emit installProgressChanged();
}

void InstallerController::handleProcessStdout() {
    if (m_installProcess == nullptr) {
        return;
    }
    m_stdoutBuffer.append(QString::fromUtf8(m_installProcess->readAllStandardOutput()));
    qsizetype newlineIdx = m_stdoutBuffer.indexOf(QLatin1Char('\n'));
    while (newlineIdx >= 0) {
        const QString line = m_stdoutBuffer.left(newlineIdx);
        m_stdoutBuffer.remove(0, newlineIdx + 1);
        parseBackendOutputLine(line, false);
        newlineIdx = m_stdoutBuffer.indexOf(QLatin1Char('\n'));
    }
}

void InstallerController::handleProcessStderr() {
    if (m_installProcess == nullptr) {
        return;
    }
    m_stderrBuffer.append(QString::fromUtf8(m_installProcess->readAllStandardError()));
    qsizetype newlineIdx = m_stderrBuffer.indexOf(QLatin1Char('\n'));
    while (newlineIdx >= 0) {
        const QString line = m_stderrBuffer.left(newlineIdx);
        m_stderrBuffer.remove(0, newlineIdx + 1);
        parseBackendOutputLine(line, true);
        newlineIdx = m_stderrBuffer.indexOf(QLatin1Char('\n'));
    }
}

void InstallerController::handleProcessError(QProcess::ProcessError error) {
    if (error == QProcess::FailedToStart) {
        cleanupConfirmationToken();
        const QString errorText = (m_installProcess != nullptr)
                                      ? m_installProcess->errorString()
                                      : QStringLiteral("Failed to launch installer backend.");
        m_installError = QStringLiteral("Could not launch installer backend: %1").arg(errorText);
        if (!m_installLog.isEmpty()) {
            m_installLog.append(QLatin1Char('\n'));
        }
        m_installLog.append(m_installError);
        m_installState = QStringLiteral("failed");
        if (m_installProcess != nullptr) {
            m_installProcess->deleteLater();
            m_installProcess = nullptr;
        }
        emit installProgressChanged();
        emitValidationAndMeta();
    } else if (m_installProcess != nullptr && m_installError.isEmpty()) {
        m_installError = m_installProcess->errorString();
    }
}

void InstallerController::handleProcessFinished(int exitCode, QProcess::ExitStatus exitStatus) {
    handleProcessStdout();
    handleProcessStderr();
    if (!m_stdoutBuffer.trimmed().isEmpty()) {
        parseBackendOutputLine(m_stdoutBuffer, false);
        m_stdoutBuffer.clear();
    }
    if (!m_stderrBuffer.trimmed().isEmpty()) {
        parseBackendOutputLine(m_stderrBuffer, true);
        m_stderrBuffer.clear();
    }

    cleanupConfirmationToken();

    if (m_installProcess != nullptr) {
        m_installProcess->deleteLater();
        m_installProcess = nullptr;
    }

    if (exitStatus == QProcess::NormalExit && exitCode == 0) {
        m_installPercent = 100;
        if (m_installPhase.isEmpty() || m_installPhase == QLatin1String("Preparing installation...")) {
            m_installPhase = QStringLiteral("Installation complete");
        }
        m_installError.clear();
        m_installState = QStringLiteral("succeeded");
    } else if (m_cancelRequested) {
        m_installState = QStringLiteral("failed");
        m_installPhase = QStringLiteral("Installation cancelled");
        m_installError = QStringLiteral(
            "Installation was cancelled by user. Storage will be rescanned before retrying.");
    } else {
        m_installState = QStringLiteral("failed");
        if (!m_lastStderrLine.isEmpty()) {
            m_installError = m_lastStderrLine;
        } else if (m_installError.isEmpty()) {
            m_installError = QStringLiteral("Installer backend exited with status %1.").arg(exitCode);
        }
    }

    emit installProgressChanged();
    emitValidationAndMeta();
}

void InstallerController::returnToReview() {
    if (m_installState != QLatin1String("failed")) {
        return;
    }
    const bool wasCancelRequested = m_cancelRequested;
    m_cancelRequested = false;
    m_installState = QStringLiteral("idle");
    m_installPercent = 0;
    m_installPhase.clear();
    m_installError.clear();
    m_eraseConfirmation.clear();
    m_currentStep = kStepCount - 1;
    emit currentStepChanged();
    if (wasCancelRequested) {
        emit cancelRequestedChanged();
    }
    emit installProgressChanged();
    emitValidationAndMeta();
    if (m_autoProbeSystem) {
        scanDisks();
    }
}

bool InstallerController::rebootSystem() {
    if (QProcess::startDetached(QStringLiteral("systemctl"), {QStringLiteral("reboot")})) {
        return true;
    }
    return QProcess::startDetached(
        QStringLiteral("pkexec"),
        {QStringLiteral("systemctl"), QStringLiteral("reboot")});
}

// --- Configuration & Test Hooks --------------------------------------------

void InstallerController::setZoneinfoRoot(const QString &zoneinfoRoot) {
    if (m_zoneinfoRoot == zoneinfoRoot) {
        return;
    }
    m_zoneinfoRoot = zoneinfoRoot;
    m_timezones = SystemCatalog::loadTimezones(m_zoneinfoRoot);
    rebuildFilteredTimezones();
    emit timezoneChanged();
    emit timezonePreviewChanged();
    emit timezoneFilterChanged();
    emitValidationAndMeta();
}

void InstallerController::setConfirmDir(const QString &confirmDir) {
    m_confirmDir = confirmDir;
}

void InstallerController::setBackendCommand(const QString &program, const QStringList &prefixArgs) {
    m_customBackendProgram = program;
    m_customBackendPrefixArgs = prefixArgs;
}

void InstallerController::clearBackendCommand() {
    m_customBackendProgram.clear();
    m_customBackendPrefixArgs.clear();
}

}  // namespace markinstaller
