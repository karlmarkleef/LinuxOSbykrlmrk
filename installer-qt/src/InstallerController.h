#pragma once

#include "SystemCatalog.h"

#include <QObject>
#include <QProcess>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QTimer>
#include <QVariantList>
#include <QVariantMap>

namespace markinstaller {

class InstallerController : public QObject {
    Q_OBJECT

    // Navigation & step gating
    Q_PROPERTY(int currentStep READ currentStep WRITE setCurrentStep NOTIFY currentStepChanged)
    Q_PROPERTY(int totalSteps READ totalSteps CONSTANT)
    Q_PROPERTY(bool currentStepValid READ currentStepValid NOTIFY validationChanged)
    Q_PROPERTY(bool allStepsValid READ allStepsValid NOTIFY validationChanged)
    Q_PROPERTY(QString overallValidationError READ overallValidationError NOTIFY validationChanged)
    Q_PROPERTY(QStringList stepTitles READ stepTitles CONSTANT)

    // Machine & branding info (read-only)
    Q_PROPERTY(QString osName READ osName NOTIFY machineInfoChanged)
    Q_PROPERTY(QString osVersion READ osVersion NOTIFY machineInfoChanged)
    Q_PROPERTY(QString osPrettyName READ osPrettyName NOTIFY machineInfoChanged)
    Q_PROPERTY(QString logoUrl READ logoUrl NOTIFY machineInfoChanged)
    Q_PROPERTY(bool hasLogo READ hasLogo NOTIFY machineInfoChanged)
    Q_PROPERTY(QString cpuModel READ cpuModel NOTIFY machineInfoChanged)
    Q_PROPERTY(int cpuThreads READ cpuThreads NOTIFY machineInfoChanged)
    Q_PROPERTY(QString ramDisplay READ ramDisplay NOTIFY machineInfoChanged)
    Q_PROPERTY(QString firmwareMode READ firmwareMode NOTIFY machineInfoChanged)
    Q_PROPERTY(QString recommendedProfile READ recommendedProfile NOTIFY machineInfoChanged)

    // Step 1: Language, Region & Date Format
    Q_PROPERTY(QString locale READ locale WRITE setLocale NOTIFY regionSettingsChanged)
    Q_PROPERTY(QString region READ region WRITE setRegion NOTIFY regionSettingsChanged)
    Q_PROPERTY(bool regionMatchesLanguage READ regionMatchesLanguage WRITE setRegionMatchesLanguage NOTIFY regionSettingsChanged)
    Q_PROPERTY(QString dateFormat READ dateFormat WRITE setDateFormat NOTIFY regionSettingsChanged)
    Q_PROPERTY(QString dateFormatLabel READ dateFormatLabel NOTIFY regionSettingsChanged)
    Q_PROPERTY(QString localeSearchQuery READ localeSearchQuery WRITE setLocaleSearchQuery NOTIFY localeFilterChanged)
    Q_PROPERTY(QVariantList filteredLocales READ filteredLocales NOTIFY localeFilterChanged)
    Q_PROPERTY(QVariantList regionChoices READ regionChoices NOTIFY regionSettingsChanged)
    Q_PROPERTY(QVariantList dateFormats READ dateFormats CONSTANT)
    Q_PROPERTY(QString regionValidationError READ regionValidationError NOTIFY validationChanged)
    Q_PROPERTY(int clockTick READ clockTick NOTIFY clockTickChanged)

    // Step 2: Timezone
    Q_PROPERTY(QString timezone READ timezone WRITE setTimezone NOTIFY timezoneChanged)
    Q_PROPERTY(bool timezoneValid READ timezoneValid NOTIFY timezoneChanged)
    Q_PROPERTY(QString timezoneOffset READ timezoneOffset NOTIFY timezoneChanged)
    Q_PROPERTY(QString timezoneLocalTime READ timezoneLocalTime NOTIFY timezonePreviewChanged)
    Q_PROPERTY(QString timezoneValidationError READ timezoneValidationError NOTIFY validationChanged)
    Q_PROPERTY(QString timezoneSearchQuery READ timezoneSearchQuery WRITE setTimezoneSearchQuery NOTIFY timezoneFilterChanged)
    Q_PROPERTY(QVariantList filteredTimezones READ filteredTimezones NOTIFY timezoneFilterChanged)
    Q_PROPERTY(int totalTimezoneCount READ totalTimezoneCount NOTIFY timezoneFilterChanged)
    Q_PROPERTY(QStringList quickTimezones READ quickTimezones CONSTANT)

    // Step 3: Keyboard
    Q_PROPERTY(QString keyboardLayout READ keyboardLayout WRITE setKeyboardLayout NOTIFY keyboardChanged)
    Q_PROPERTY(QString keyboardLayoutLabel READ keyboardLayoutLabel NOTIFY keyboardChanged)
    Q_PROPERTY(QString keyboardVariant READ keyboardVariant WRITE setKeyboardVariant NOTIFY keyboardChanged)
    Q_PROPERTY(QString keyboardVariantLabel READ keyboardVariantLabel NOTIFY keyboardChanged)
    Q_PROPERTY(QString keyboardSearchQuery READ keyboardSearchQuery WRITE setKeyboardSearchQuery NOTIFY keyboardFilterChanged)
    Q_PROPERTY(QVariantList filteredKeyboardLayouts READ filteredKeyboardLayouts NOTIFY keyboardFilterChanged)
    Q_PROPERTY(QVariantList availableKeyboardVariants READ availableKeyboardVariants NOTIFY keyboardChanged)
    Q_PROPERTY(QString keyboardValidationError READ keyboardValidationError NOTIFY validationChanged)

    // Step 4: System Identity
    Q_PROPERTY(QString fullName READ fullName WRITE setFullName NOTIFY identityChanged)
    Q_PROPERTY(QString username READ username WRITE setUsername NOTIFY identityChanged)
    Q_PROPERTY(QString hostname READ hostname WRITE setHostname NOTIFY identityChanged)
    Q_PROPERTY(QString password READ password WRITE setPassword NOTIFY identityChanged)
    Q_PROPERTY(QString confirmPassword READ confirmPassword WRITE setConfirmPassword NOTIFY identityChanged)
    Q_PROPERTY(QString fullNameError READ fullNameError NOTIFY validationChanged)
    Q_PROPERTY(QString usernameError READ usernameError NOTIFY validationChanged)
    Q_PROPERTY(QString hostnameError READ hostnameError NOTIFY validationChanged)
    Q_PROPERTY(QString passwordError READ passwordError NOTIFY validationChanged)
    Q_PROPERTY(QString identityValidationError READ identityValidationError NOTIFY validationChanged)

    // Step 5: Storage & System
    Q_PROPERTY(QVariantList availableDisks READ availableDisks NOTIFY storageChanged)
    Q_PROPERTY(bool scanningDisks READ scanningDisks NOTIFY storageChanged)
    Q_PROPERTY(QString diskScanError READ diskScanError NOTIFY storageChanged)
    Q_PROPERTY(QString liveMediumDisk READ liveMediumDisk NOTIFY storageChanged)
    Q_PROPERTY(bool excludedLiveMedium READ excludedLiveMedium NOTIFY storageChanged)
    Q_PROPERTY(int excludedSmallDiskCount READ excludedSmallDiskCount NOTIFY storageChanged)
    Q_PROPERTY(int excludedReadOnlyDiskCount READ excludedReadOnlyDiskCount NOTIFY storageChanged)
    Q_PROPERTY(QString selectedDiskPath READ selectedDiskPath NOTIFY storageChanged)
    Q_PROPERTY(qint64 selectedDiskSizeBytes READ selectedDiskSizeBytes NOTIFY storageChanged)
    Q_PROPERTY(QString selectedDiskSizeDisplay READ selectedDiskSizeDisplay NOTIFY storageChanged)
    Q_PROPERTY(QString selectedDiskModel READ selectedDiskModel NOTIFY storageChanged)
    Q_PROPERTY(QString filesystem READ filesystem WRITE setFilesystem NOTIFY storageChanged)
    Q_PROPERTY(bool includeSwap READ includeSwap WRITE setIncludeSwap NOTIFY storageChanged)
    Q_PROPERTY(QString performanceProfile READ performanceProfile WRITE setPerformanceProfile NOTIFY storageChanged)
    Q_PROPERTY(QStringList availableFilesystems READ availableFilesystems CONSTANT)
    Q_PROPERTY(QStringList availablePerformanceProfiles READ availablePerformanceProfiles CONSTANT)
    Q_PROPERTY(QString storageValidationError READ storageValidationError NOTIFY validationChanged)

    // Partition-first storage topology & mode selection
    Q_PROPERTY(QString installMode READ installMode WRITE setInstallMode NOTIFY storageChanged)
    Q_PROPERTY(bool windowsDetected READ windowsDetected NOTIFY storageChanged)
    Q_PROPERTY(QString windowsEspPath READ windowsEspPath NOTIFY storageChanged)
    Q_PROPERTY(QString windowsEspUuid READ windowsEspUuid NOTIFY storageChanged)
    Q_PROPERTY(QString shrinkGuidance READ shrinkGuidance NOTIFY storageChanged)
    Q_PROPERTY(QVariantList topologyDisks READ topologyDisks NOTIFY storageChanged)
    Q_PROPERTY(QVariantList availablePartitions READ availablePartitions NOTIFY storageChanged)
    Q_PROPERTY(QVariantList availableEfiPartitions READ availableEfiPartitions NOTIFY storageChanged)
    Q_PROPERTY(QVariantList availableFreeRegions READ availableFreeRegions NOTIFY storageChanged)
    Q_PROPERTY(QString selectedRootPartition READ selectedRootPartition NOTIFY storageChanged)
    Q_PROPERTY(QVariantMap selectedRootPartitionInfo READ selectedRootPartitionInfo NOTIFY storageChanged)
    Q_PROPERTY(QString selectedEfiPartition READ selectedEfiPartition NOTIFY storageChanged)
    Q_PROPERTY(QString selectedHomePartition READ selectedHomePartition NOTIFY storageChanged)
    Q_PROPERTY(bool formatHome READ formatHome WRITE setFormatHome NOTIFY storageChanged)
    Q_PROPERTY(qint64 selectedFreeStartSector READ selectedFreeStartSector NOTIFY storageChanged)
    Q_PROPERTY(qint64 selectedFreeSizeBytes READ selectedFreeSizeBytes NOTIFY storageChanged)
    Q_PROPERTY(QVariantList modifiedPartitions READ modifiedPartitions NOTIFY storageChanged)
    Q_PROPERTY(QVariantList untouchedPartitions READ untouchedPartitions NOTIFY storageChanged)
    Q_PROPERTY(QString expectedConfirmationWord READ expectedConfirmationWord NOTIFY storageChanged)
    Q_PROPERTY(QString bootloaderSummary READ bootloaderSummary NOTIFY storageChanged)
    Q_PROPERTY(QString destructiveSummaryText READ destructiveSummaryText NOTIFY storageChanged)
    Q_PROPERTY(QString installTargetSummary READ installTargetSummary NOTIFY storageChanged)

    // Step 6: Review, Confirmation & Execution
    Q_PROPERTY(QString eraseConfirmation READ eraseConfirmation WRITE setEraseConfirmation NOTIFY installMetaChanged)
    Q_PROPERTY(bool eraseConfirmed READ eraseConfirmed NOTIFY installMetaChanged)
    Q_PROPERTY(bool canStartInstall READ canStartInstall NOTIFY installMetaChanged)
    Q_PROPERTY(bool cancelRequested READ cancelRequested NOTIFY cancelRequestedChanged)
    Q_PROPERTY(QString installState READ installState NOTIFY installProgressChanged)
    Q_PROPERTY(int installPercent READ installPercent NOTIFY installProgressChanged)
    Q_PROPERTY(QString installPhase READ installPhase NOTIFY installProgressChanged)
    Q_PROPERTY(QString installLog READ installLog NOTIFY installProgressChanged)
    Q_PROPERTY(QString installError READ installError NOTIFY installProgressChanged)

public:
    static constexpr int kStepCount = 7;

    explicit InstallerController(bool autoProbeSystem = true, QObject *parent = nullptr);
    ~InstallerController() override;

    // Navigation
    int currentStep() const { return m_currentStep; }
    void setCurrentStep(int step);
    int totalSteps() const { return kStepCount; }
    bool currentStepValid() const;
    bool allStepsValid() const;
    QString overallValidationError() const;
    QStringList stepTitles() const;

    Q_INVOKABLE bool isStepValid(int stepIndex) const;
    Q_INVOKABLE QString stepSummary(int stepIndex) const;
    Q_INVOKABLE bool canNavigateToStep(int stepIndex) const;
    Q_INVOKABLE bool goNext();
    Q_INVOKABLE bool goBack();
    Q_INVOKABLE bool goToStep(int stepIndex);

    // Machine info
    QString osName() const { return m_machineInfo.osName; }
    QString osVersion() const { return m_machineInfo.osVersion; }
    QString osPrettyName() const { return m_machineInfo.osPrettyName; }
    QString logoUrl() const;
    bool hasLogo() const { return m_machineInfo.hasLogo; }
    QString cpuModel() const { return m_machineInfo.cpuModel; }
    int cpuThreads() const { return m_machineInfo.cpuThreads; }
    QString ramDisplay() const { return m_machineInfo.ramDisplay; }
    QString firmwareMode() const { return m_machineInfo.firmwareMode; }
    QString recommendedProfile() const { return m_machineInfo.recommendedProfile; }

    // Language & Region
    QString locale() const { return m_locale; }
    void setLocale(const QString &locale);
    QString region() const { return m_region; }
    void setRegion(const QString &region);
    bool regionMatchesLanguage() const { return m_regionMatchesLanguage; }
    void setRegionMatchesLanguage(bool match);
    QString dateFormat() const { return m_dateFormat; }
    void setDateFormat(const QString &formatId);
    QString dateFormatLabel() const;
    QString localeSearchQuery() const { return m_localeSearchQuery; }
    void setLocaleSearchQuery(const QString &query);
    QVariantList filteredLocales() const { return m_filteredLocales; }
    QVariantList regionChoices() const;
    QVariantList dateFormats() const;
    QString regionValidationError() const;
    int clockTick() const { return m_clockTick; }
    Q_INVOKABLE QString formatDatePreview(const QString &formatId) const;

    // Timezone
    QString timezone() const { return m_timezone; }
    void setTimezone(const QString &timezone);
    bool timezoneValid() const;
    QString timezoneOffset() const;
    QString timezoneLocalTime() const;
    QString timezoneValidationError() const;
    QString timezoneSearchQuery() const { return m_timezoneSearchQuery; }
    void setTimezoneSearchQuery(const QString &query);
    QVariantList filteredTimezones() const { return m_filteredTimezones; }
    int totalTimezoneCount() const { return static_cast<int>(m_timezones.size()); }
    QStringList quickTimezones() const;

    // Keyboard
    QString keyboardLayout() const { return m_keyboardLayout; }
    void setKeyboardLayout(const QString &layout);
    QString keyboardLayoutLabel() const;
    QString keyboardVariant() const { return m_keyboardVariant; }
    void setKeyboardVariant(const QString &variant);
    QString keyboardVariantLabel() const;
    QString keyboardSearchQuery() const { return m_keyboardSearchQuery; }
    void setKeyboardSearchQuery(const QString &query);
    QVariantList filteredKeyboardLayouts() const { return m_filteredKeyboardLayouts; }
    QVariantList availableKeyboardVariants() const;
    QString keyboardValidationError() const;

    // Identity
    QString fullName() const { return m_fullName; }
    void setFullName(const QString &fullName);
    QString username() const { return m_username; }
    void setUsername(const QString &username);
    QString hostname() const { return m_hostname; }
    void setHostname(const QString &hostname);
    QString password() const { return m_password; }
    void setPassword(const QString &password);
    QString confirmPassword() const { return m_confirmPassword; }
    void setConfirmPassword(const QString &confirmPassword);
    QString fullNameError() const;
    QString usernameError() const;
    QString hostnameError() const;
    QString passwordError() const;
    QString identityValidationError() const;

    // Storage
    QVariantList availableDisks() const { return m_availableDisksVariant; }
    bool scanningDisks() const { return m_scanningDisks; }
    QString diskScanError() const { return m_diskScanError; }
    QString liveMediumDisk() const { return m_liveMediumDisk; }
    bool excludedLiveMedium() const { return m_excludedLiveMedium; }
    int excludedSmallDiskCount() const { return m_excludedSmallDiskCount; }
    int excludedReadOnlyDiskCount() const { return m_excludedReadOnlyDiskCount; }
    QString selectedDiskPath() const { return m_selectedDiskPath; }
    qint64 selectedDiskSizeBytes() const { return m_selectedDiskSizeBytes; }
    QString selectedDiskSizeDisplay() const;
    QString selectedDiskModel() const { return m_selectedDiskModel; }
    QString filesystem() const { return m_filesystem; }
    void setFilesystem(const QString &filesystem);
    bool includeSwap() const { return m_includeSwap; }
    void setIncludeSwap(bool includeSwap);
    QString performanceProfile() const { return m_performanceProfile; }
    void setPerformanceProfile(const QString &profile);
    QStringList availableFilesystems() const;
    QStringList availablePerformanceProfiles() const;
    QString storageValidationError() const;

    Q_INVOKABLE void scanDisks();
    Q_INVOKABLE bool selectDisk(const QString &diskPath);
    Q_INVOKABLE void clearDiskSelection();

    // Partition-first topology getters & selectors
    QString installMode() const { return m_installMode; }
    void setInstallMode(const QString &mode);
    bool windowsDetected() const { return m_windowsDetected; }
    QString windowsEspPath() const { return m_windowsEspPath; }
    QString windowsEspUuid() const { return m_windowsEspUuid; }
    QString shrinkGuidance() const { return m_shrinkGuidance; }
    QVariantList topologyDisks() const { return m_topologyDisksVariant; }
    QVariantList availablePartitions() const { return m_availablePartitionsVariant; }
    QVariantList availableEfiPartitions() const { return m_availableEfiPartitionsVariant; }
    QVariantList availableFreeRegions() const { return m_availableFreeRegionsVariant; }
    QString selectedRootPartition() const { return m_selectedRootPartition; }
    QVariantMap selectedRootPartitionInfo() const;
    QString selectedEfiPartition() const { return m_selectedEfiPartition; }
    QString selectedHomePartition() const { return m_selectedHomePartition; }
    bool formatHome() const { return m_formatHome; }
    void setFormatHome(bool formatHome);
    qint64 selectedFreeStartSector() const { return m_selectedFreeStartSector; }
    qint64 selectedFreeSizeBytes() const { return m_selectedFreeSizeBytes; }
    QVariantList modifiedPartitions() const;
    QVariantList untouchedPartitions() const;
    QString expectedConfirmationWord() const;
    QString bootloaderSummary() const;
    QString destructiveSummaryText() const;
    QString installTargetSummary() const;

    Q_INVOKABLE bool selectInstallMode(const QString &mode);
    Q_INVOKABLE bool selectRootPartition(const QString &path);
    Q_INVOKABLE bool selectEfiPartition(const QString &path);
    Q_INVOKABLE bool selectHomePartition(const QString &path);
    Q_INVOKABLE bool selectFreeRegion(const QString &diskPath, qint64 startSector, qint64 sizeBytes);
    Q_INVOKABLE void loadStorageTopologyJsonForTest(const QByteArray &json);

    // Review & Install
    QString eraseConfirmation() const { return m_eraseConfirmation; }
    void setEraseConfirmation(const QString &value);
    bool eraseConfirmed() const;
    bool canStartInstall() const;
    bool cancelRequested() const { return m_cancelRequested; }
    QString installState() const { return m_installState; }
    int installPercent() const { return m_installPercent; }
    QString installPhase() const { return m_installPhase; }
    QString installLog() const { return m_installLog; }
    QString installError() const { return m_installError; }

    Q_INVOKABLE bool startInstall();
    Q_INVOKABLE void cancelInstall();
    Q_INVOKABLE void returnToReview();
    Q_INVOKABLE bool rebootSystem();

    // C++ configuration & testing hooks
    void setZoneinfoRoot(const QString &zoneinfoRoot);
    QString zoneinfoRoot() const { return m_zoneinfoRoot; }
    void setConfirmDir(const QString &confirmDir);
    QString confirmDir() const { return m_confirmDir; }
    void setBackendCommand(const QString &program, const QStringList &prefixArgs = {});
    void clearBackendCommand();
    void applyDiskScanResult(const DiskScanResult &result);
    void applyStorageTopologyResult(const StorageTopologyResult &result);
    void loadDisksFromLsblkJson(const QByteArray &jsonBytes, const QString &liveMediumPath = QString());
    QStringList buildBackendArguments(const QString &confirmTokenPath) const;
    QString lastConfirmationTokenPath() const { return m_lastConfirmTokenPath; }
    void parseBackendOutputLine(const QString &line, bool isStderr = false);

signals:
    void currentStepChanged();
    void validationChanged();
    void machineInfoChanged();
    void regionSettingsChanged();
    void localeFilterChanged();
    void clockTickChanged();
    void timezoneChanged();
    void timezonePreviewChanged();
    void timezoneFilterChanged();
    void keyboardChanged();
    void keyboardFilterChanged();
    void identityChanged();
    void storageChanged();
    void installMetaChanged();
    void cancelRequestedChanged();
    void installProgressChanged();

private:
    void rebuildFilteredLocales();
    void rebuildFilteredTimezones();
    void rebuildFilteredKeyboardLayouts();
    void rebuildDiskVariantList();
    void rebuildTopologyVariantLists();
    void runStorageInspectProcess(
        const QString &liveDisk,
        const QString &program,
        const QStringList &args,
        const QString &fallbackProgram,
        const QStringList &fallbackArgs);
    void startLsblkFallbackScan(const QString &liveDisk, const QString &fallbackWarning = QString());
    bool isSelectedDiskEligible() const;
    bool isUefiFirmware() const;
    bool isUnallocatedMode() const;
    static QVariantMap partitionEntryToVariantMap(const PartitionEntry &p);
    const PartitionEntry *findPartitionByPath(const QString &path) const;
    const PartitionEntry *findEfiPartitionByPath(const QString &path) const;
    const FreeRegionEntry *findSelectedFreeRegion() const;
    void syncSelectedDiskMetadata(const QString &diskPath);
    QString createConfirmationToken(QString *errorOut);
    void cleanupConfirmationToken();
    void handleProcessStdout();
    void handleProcessStderr();
    void handleProcessError(QProcess::ProcessError error);
    void handleProcessFinished(int exitCode, QProcess::ExitStatus exitStatus);
    void emitValidationAndMeta();

    int m_currentStep = 0;
    bool m_autoProbeSystem = true;
    MachineInfo m_machineInfo;

    QString m_zoneinfoRoot = QStringLiteral("/usr/share/zoneinfo");
    QString m_confirmDir = QStringLiteral("/tmp");

    // Catalogs
    QList<LocaleEntry> m_locales;
    QSet<QString> m_allowedLocaleIds;
    QList<LocaleEntry> m_curatedRegionLocales;
    QList<TimezoneEntry> m_timezones;
    QList<KeyboardLayoutEntry> m_keyboardLayouts;

    // Region / Locale state
    QString m_locale = QStringLiteral("en_US.UTF-8");
    QString m_region = QStringLiteral("en_US.UTF-8");
    bool m_regionMatchesLanguage = true;
    QString m_dateFormat = QStringLiteral("24h-iso");
    QString m_localeSearchQuery;
    QVariantList m_filteredLocales;

    // Timezone state
    QString m_timezone = QStringLiteral("UTC");
    QString m_timezoneSearchQuery;
    QVariantList m_filteredTimezones;

    // Keyboard state
    QString m_keyboardLayout = QStringLiteral("us");
    QString m_keyboardVariant;
    QString m_keyboardSearchQuery;
    QVariantList m_filteredKeyboardLayouts;

    // Identity state
    QString m_fullName;
    QString m_username;
    QString m_hostname = QStringLiteral("marklinux");
    QString m_password;
    QString m_confirmPassword;

    // Storage state (NEVER auto-select a disk)
    QList<DiskEntry> m_availableDisks;
    QVariantList m_availableDisksVariant;
    bool m_scanningDisks = false;
    QString m_diskScanError;
    QString m_liveMediumDisk;
    bool m_excludedLiveMedium = false;
    int m_excludedSmallDiskCount = 0;
    int m_excludedReadOnlyDiskCount = 0;
    QString m_selectedDiskPath;
    qint64 m_selectedDiskSizeBytes = 0;
    QString m_selectedDiskModel;
    QString m_filesystem = QStringLiteral("ext4");
    bool m_includeSwap = true;
    QString m_performanceProfile = QStringLiteral("Balanced");

    // Partition-first topology & selection state
    QString m_installMode = QStringLiteral("erase_disk");
    bool m_installModeExplicitlySet = false;
    bool m_windowsDetected = false;
    QString m_windowsEspPath;
    QString m_windowsEspUuid;
    QString m_windowsBootmgfwRelpath;
    QString m_shrinkGuidance;
    QList<TopologyDiskEntry> m_topologyDisks;
    QList<PartitionEntry> m_allPartitions;
    QList<PartitionEntry> m_efiPartitions;
    QList<FreeRegionEntry> m_allFreeRegions;
    QVariantList m_topologyDisksVariant;
    QVariantList m_availablePartitionsVariant;
    QVariantList m_availableEfiPartitionsVariant;
    QVariantList m_availableFreeRegionsVariant;
    QString m_selectedRootPartition;
    QString m_selectedEfiPartition;
    QString m_selectedHomePartition;
    bool m_formatHome = false;
    qint64 m_selectedFreeStartSector = -1;
    qint64 m_selectedFreeSizeBytes = 0;

    // Review & Install state
    QString m_eraseConfirmation;
    bool m_cancelRequested = false;
    QString m_installState = QStringLiteral("idle");
    int m_installPercent = 0;
    QString m_installPhase;
    QString m_installLog;
    QString m_installError;
    QString m_activeConfirmToken;
    QString m_activeCancelFile;
    QString m_lastConfirmTokenPath;
    QString m_stdoutBuffer;
    QString m_stderrBuffer;
    QString m_lastStderrLine;

    // Optional test override for backend command
    QString m_customBackendProgram;
    QStringList m_customBackendPrefixArgs;

    // Async processes & clock timer
    QProcess *m_scanProcess = nullptr;
    QProcess *m_installProcess = nullptr;
    QTimer m_clockTimer;
    int m_clockTick = 0;
};

}  // namespace markinstaller
