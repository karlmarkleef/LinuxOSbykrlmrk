#include "InstallerController.h"
#include "SystemCatalog.h"

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QMetaType>
#include <QQmlComponent>
#include <QQmlContext>
#include <QQmlEngine>
#include <QQuickItem>
#include <QQuickStyle>
#include <QSet>
#include <QTemporaryDir>
#include <QTest>
#include <QVariantMap>

#include <memory>

using namespace markinstaller;

namespace {

QByteArray sampleLsblkJson() {
    return QByteArrayLiteral(R"JSON({
        "blockdevices": [
            {"path": "/dev/sda", "size": 68719476736, "model": "Live ISO USB", "type": "disk", "ro": false},
            {"path": "/dev/sdb", "size": 53687091200, "model": "VMware Virtual S", "type": "disk", "ro": false},
            {"path": "/dev/nvme0n1", "size": 274877906944, "model": "Mark NVMe SSD", "type": "disk", "ro": 0},
            {"path": "/dev/sdc", "size": 10737418240, "model": "Too Small Disk", "type": "disk", "ro": false},
            {"path": "/dev/sdd", "size": 42949672960, "model": "Read Only Disk", "type": "disk", "ro": true},
            {"path": "/dev/sdb1", "size": 42949672960, "model": "Partition Entry", "type": "part", "ro": false},
            {"path": "/dev/sr0", "size": 4294967296, "model": "Virtual CDROM", "type": "rom", "ro": true}
        ]
    })JSON");
}

void populateValidController(InstallerController &controller) {
    controller.setLocale(QStringLiteral("vi_VN.UTF-8"));
    controller.setRegionMatchesLanguage(false);
    controller.setRegion(QStringLiteral("en_US.UTF-8"));
    controller.setDateFormat(QStringLiteral("24h-dmy"));
    controller.setTimezone(QStringLiteral("Asia/Ho_Chi_Minh"));
    controller.setKeyboardLayout(QStringLiteral("vn"));
    controller.setKeyboardVariant(QStringLiteral("us"));
    controller.setFullName(QStringLiteral("Mark Tester"));
    controller.setUsername(QStringLiteral("markuser"));
    controller.setHostname(QStringLiteral("marklinux-vm"));
    controller.setPassword(QStringLiteral("S3cure!Pass#2026"));
    controller.setConfirmPassword(QStringLiteral("S3cure!Pass#2026"));
    controller.loadDisksFromLsblkJson(sampleLsblkJson(), QStringLiteral("/dev/sda1"));
    controller.selectDisk(QStringLiteral("/dev/sdb"));
    controller.setFilesystem(QStringLiteral("btrfs"));
    controller.setIncludeSwap(false);
    controller.setPerformanceProfile(QStringLiteral("Cinematic"));
}

}  // namespace

class TestInstallerController : public QObject {
    Q_OBJECT

private slots:
    void initTestCase();
    void testQmlMainLoadsWithoutErrors();
    void testStepNavigationAndGating();
    void testTimezoneCatalogSearchAndValidation();
    void testLocaleRegionAndDateFormatValidation();
    void testKeyboardLayoutAndVariantValidation();
    void testIdentityValidation();
    void testStorageParsingFilteringAndNoAutoSelect();
    void testReviewEraseGateAndBackendArguments();
    void testMockBackendExecutionAndFailureRecovery();
    void testParseStorageTopologyJson();
    void testDualBootAlongsideModeValidationAndShrinkGuidance();
    void testDualBootExistingPartitionModeAndProtectionGuards();
    void testDualBootManualModeWithHomeAndMultiEfiSelection();
    void testHierarchicalTopologyDisksAndFsUsage();
    void testPureLinuxOsDataSeparationWorkflow();
    void testUnallocatedModeValidationAndBackendArgs();
    void testModeSwitchToEraseDiskClearsPreselectedDisk();
    void testMissingEfiPartitionBlocksPartitionModes();
    void testManualModeUnformattedAndSwapHomeGuards();
    void testDeviceDisappearanceOnRescanClearsSelections();
    void testCancelInstallAndReturnToReviewRecovery();
    void testLoopDeviceValidationAndPartitionMatching();
    void testInstallTargetSummaryAndQmlModeAwareText();
};

void TestInstallerController::initTestCase() {
    QQuickStyle::setStyle(QStringLiteral("Basic"));
}

void TestInstallerController::testQmlMainLoadsWithoutErrors() {
    InstallerController controller(false);
    QQmlEngine engine;
    engine.rootContext()->setContextProperty(QStringLiteral("installerController"), &controller);

    QQmlComponent component(&engine);
    component.loadFromModule(QStringLiteral("MarkInstaller"), QStringLiteral("Main"));

    QVERIFY2(
        component.status() == QQmlComponent::Ready,
        qPrintable(QStringLiteral("Main.qml failed to compile: %1").arg(component.errorString())));
    QVERIFY2(
        component.errors().isEmpty(),
        qPrintable(component.errorString()));

    std::unique_ptr<QObject> rootObject(component.create());
    QVERIFY2(
        rootObject != nullptr,
        qPrintable(QStringLiteral("Main.qml failed to instantiate: %1").arg(component.errorString())));
    QVERIFY2(
        component.errors().isEmpty(),
        qPrintable(component.errorString()));

    // Walk across wizard steps while QML bindings are active to ensure zero runtime binding errors.
    populateValidController(controller);
    for (int step = 0; step < controller.totalSteps(); ++step) {
        QVERIFY(controller.goToStep(step));
        QCoreApplication::processEvents();
    }
    rootObject.reset();
    QCoreApplication::processEvents();
}

void TestInstallerController::testStepNavigationAndGating() {
    InstallerController controller(false);

    QCOMPARE(controller.currentStep(), 0);
    QCOMPARE(controller.totalSteps(), 7);
    QVERIFY(!controller.goBack());
    QCOMPARE(controller.currentStep(), 0);

    // Steps 0..3 have valid defaults.
    QVERIFY(controller.goNext());
    QCOMPARE(controller.currentStep(), 1);
    QVERIFY(controller.goNext());
    QCOMPARE(controller.currentStep(), 2);
    QVERIFY(controller.goNext());
    QCOMPARE(controller.currentStep(), 3);
    QVERIFY(controller.goNext());
    QCOMPARE(controller.currentStep(), 4);

    // Step 4 (Identity) is incomplete by default, blocking forward navigation.
    QVERIFY(!controller.currentStepValid());
    QVERIFY(!controller.goNext());
    QVERIFY(!controller.goToStep(5));
    QVERIFY(!controller.goToStep(6));
    QCOMPARE(controller.currentStep(), 4);

    // Fill valid identity -> can advance to step 5 (Storage).
    controller.setFullName(QStringLiteral("Mark User"));
    controller.setUsername(QStringLiteral("markuser"));
    controller.setHostname(QStringLiteral("markbox"));
    controller.setPassword(QStringLiteral("pass1234"));
    controller.setConfirmPassword(QStringLiteral("pass1234"));
    QVERIFY(controller.currentStepValid());
    QVERIFY(controller.goNext());
    QCOMPARE(controller.currentStep(), 5);

    // Step 5 (Storage) blocks advancement until a disk is explicitly selected.
    controller.loadDisksFromLsblkJson(sampleLsblkJson(), QStringLiteral("/dev/sda"));
    QVERIFY(controller.selectedDiskPath().isEmpty());
    QVERIFY(!controller.currentStepValid());
    QVERIFY(!controller.goNext());

    QVERIFY(controller.selectDisk(QStringLiteral("/dev/sdb")));
    QVERIFY(controller.currentStepValid());
    QVERIFY(controller.goNext());
    QCOMPARE(controller.currentStep(), 6);

    // Upper bound enforced.
    QVERIFY(!controller.goNext());
    QCOMPARE(controller.currentStep(), 6);

    // Backward navigation always allowed.
    QVERIFY(controller.goBack());
    QCOMPARE(controller.currentStep(), 5);
    QVERIFY(controller.goToStep(0));
    QCOMPARE(controller.currentStep(), 0);
}

void TestInstallerController::testTimezoneCatalogSearchAndValidation() {
    InstallerController controller(false);

    QVERIFY(controller.totalTimezoneCount() > 0);
    QVERIFY(controller.timezoneValid());

    auto containsZone = [](const QVariantList &list, const QString &id) {
        for (const QVariant &item : list) {
            if (item.toMap().value(QStringLiteral("id")).toString() == id) {
                return true;
            }
        }
        return false;
    };

    controller.setTimezoneSearchQuery(QStringLiteral("Ho_Chi_Minh"));
    QVERIFY(containsZone(controller.filteredTimezones(), QStringLiteral("Asia/Ho_Chi_Minh")));

    controller.setTimezoneSearchQuery(QStringLiteral("Vietnam"));
    QVERIFY(containsZone(controller.filteredTimezones(), QStringLiteral("Asia/Ho_Chi_Minh")));

    controller.setTimezoneSearchQuery(QStringLiteral("vn"));
    QVERIFY(containsZone(controller.filteredTimezones(), QStringLiteral("Asia/Ho_Chi_Minh")));

    controller.setTimezone(QStringLiteral("Asia/Ho_Chi_Minh"));
    QVERIFY(controller.timezoneValid());
    QVERIFY(controller.isStepValid(2));
    QCOMPARE(controller.timezoneOffset(), QStringLiteral("UTC+07:00"));
    QVERIFY(!controller.timezoneLocalTime().isEmpty());

    // Reject invalid, path traversal, and empty timezone names.
    controller.setTimezone(QStringLiteral("Invalid/Zone"));
    QVERIFY(!controller.timezoneValid());
    QVERIFY(!controller.isStepValid(2));
    QVERIFY(!controller.timezoneValidationError().isEmpty());

    controller.setTimezone(QStringLiteral("../etc/passwd"));
    QVERIFY(!controller.timezoneValid());
    QVERIFY(!controller.isStepValid(2));

    controller.setTimezone(QString());
    QVERIFY(!controller.timezoneValid());
    QVERIFY(!controller.isStepValid(2));
}

void TestInstallerController::testLocaleRegionAndDateFormatValidation() {
    InstallerController controller(false);

    QCOMPARE(controller.locale(), QStringLiteral("en_US.UTF-8"));
    QCOMPARE(controller.region(), QStringLiteral("en_US.UTF-8"));
    QCOMPARE(controller.dateFormat(), QStringLiteral("24h-iso"));
    QVERIFY(controller.isStepValid(1));

    // Match language keeps region synced.
    controller.setLocale(QStringLiteral("vi_VN.UTF-8"));
    QCOMPARE(controller.region(), QStringLiteral("vi_VN.UTF-8"));
    QVERIFY(controller.isStepValid(1));

    // Independent region override.
    controller.setRegionMatchesLanguage(false);
    controller.setRegion(QStringLiteral("de_DE.UTF-8"));
    QCOMPARE(controller.locale(), QStringLiteral("vi_VN.UTF-8"));
    QCOMPARE(controller.region(), QStringLiteral("de_DE.UTF-8"));
    QVERIFY(controller.isStepValid(1));

    // Supported date formats and previews.
    controller.setDateFormat(QStringLiteral("24h-dmy"));
    QVERIFY(controller.isStepValid(1));
    controller.setDateFormat(QStringLiteral("12h-mdy"));
    QVERIFY(controller.isStepValid(1));
    const QString preview12h = controller.formatDatePreview(QStringLiteral("12h-mdy"));
    QVERIFY(preview12h.contains(QStringLiteral("AM")) || preview12h.contains(QStringLiteral("PM")));

    // Invalid locales / regions / date formats rejected.
    controller.setLocale(QStringLiteral("not_a_locale"));
    QVERIFY(!controller.isStepValid(1));
    QVERIFY(!controller.regionValidationError().isEmpty());

    controller.setLocale(QStringLiteral("en_US.UTF-8"));
    controller.setRegion(QStringLiteral("xx_ZZ.UTF-8"));
    QVERIFY(!controller.isStepValid(1));

    controller.setRegion(QStringLiteral("C.UTF-8"));
    QVERIFY(controller.isStepValid(1));

    controller.setDateFormat(QStringLiteral("invalid-format"));
    QVERIFY(!controller.isStepValid(1));
}

void TestInstallerController::testKeyboardLayoutAndVariantValidation() {
    InstallerController controller(false);

    QCOMPARE(controller.keyboardLayout(), QStringLiteral("us"));
    QVERIFY(controller.isStepValid(3));

    controller.setKeyboardLayout(QStringLiteral("vn"));
    QVERIFY(controller.isStepValid(3));
    QVERIFY(controller.availableKeyboardVariants().size() >= 3);

    controller.setKeyboardLayout(QStringLiteral("us"));
    controller.setKeyboardVariant(QStringLiteral("dvorak"));
    QVERIFY(controller.isStepValid(3));

    controller.setKeyboardVariant(QStringLiteral("intl"));
    QVERIFY(controller.isStepValid(3));

    // Switching to 'de' resets incompatible 'intl' variant to empty default.
    controller.setKeyboardLayout(QStringLiteral("de"));
    QCOMPARE(controller.keyboardVariant(), QString());
    QVERIFY(controller.isStepValid(3));

    // Reject unsupported layout.
    controller.setKeyboardLayout(QStringLiteral("invalid_kb"));
    QVERIFY(!controller.isStepValid(3));
    QVERIFY(!controller.keyboardValidationError().isEmpty());

    // Reject invalid variant format.
    controller.setKeyboardLayout(QStringLiteral("us"));
    controller.setKeyboardVariant(QStringLiteral("BAD VARIANT!"));
    QVERIFY(!controller.isStepValid(3));

    controller.setKeyboardVariant(QStringLiteral("../escape"));
    QVERIFY(!controller.isStepValid(3));
}

void TestInstallerController::testIdentityValidation() {
    InstallerController controller(false);

    controller.setFullName(QStringLiteral("Mark Developer"));
    controller.setUsername(QStringLiteral("markdev"));
    controller.setHostname(QStringLiteral("marklinux-01"));
    controller.setPassword(QStringLiteral("Alpha1234!"));
    controller.setConfirmPassword(QStringLiteral("Alpha1234!"));
    QVERIFY(controller.isStepValid(4));

    // Reserved username 'root' rejected.
    controller.setUsername(QStringLiteral("root"));
    QVERIFY(!controller.isStepValid(4));
    QVERIFY(controller.usernameError().contains(QStringLiteral("reserved"), Qt::CaseInsensitive));

    // Uppercase username rejected.
    controller.setUsername(QStringLiteral("MarkUser"));
    QVERIFY(!controller.isStepValid(4));

    controller.setUsername(QStringLiteral("mark_dev-1"));
    QVERIFY(controller.isStepValid(4));

    // Invalid hostname rejected.
    controller.setHostname(QStringLiteral("-invalid"));
    QVERIFY(!controller.isStepValid(4));
    controller.setHostname(QStringLiteral("BadHost"));
    QVERIFY(!controller.isStepValid(4));
    controller.setHostname(QStringLiteral("marklinux"));
    QVERIFY(controller.isStepValid(4));

    // Empty / invalid full name rejected.
    controller.setFullName(QStringLiteral("   "));
    QVERIFY(!controller.isStepValid(4));
    controller.setFullName(QStringLiteral("Bad:Name"));
    QVERIFY(!controller.isStepValid(4));
    controller.setFullName(QStringLiteral("Mark Developer"));
    QVERIFY(controller.isStepValid(4));

    // Password mismatch rejected.
    controller.setConfirmPassword(QStringLiteral("Different1234!"));
    QVERIFY(!controller.isStepValid(4));
    QVERIFY(!controller.passwordError().isEmpty());

    controller.setConfirmPassword(QStringLiteral("Alpha1234!"));
    QVERIFY(controller.isStepValid(4));
}

void TestInstallerController::testStorageParsingFilteringAndNoAutoSelect() {
    InstallerController controller(false);

    controller.loadDisksFromLsblkJson(sampleLsblkJson(), QStringLiteral("/dev/sda1"));

    // Only /dev/nvme0n1 and /dev/sdb are writable whole disks >= 20 GiB and not the live medium.
    QCOMPARE(controller.availableDisks().size(), qsizetype{2});
    QCOMPARE(controller.availableDisks().at(0).toMap().value(QStringLiteral("path")).toString(),
             QStringLiteral("/dev/nvme0n1"));
    QCOMPARE(controller.availableDisks().at(1).toMap().value(QStringLiteral("path")).toString(),
             QStringLiteral("/dev/sdb"));
    QVERIFY(controller.excludedLiveMedium());
    QCOMPARE(controller.excludedSmallDiskCount(), 1);
    QCOMPARE(controller.excludedReadOnlyDiskCount(), 1);

    // CRITICAL: No disk is ever auto-selected!
    QVERIFY(controller.selectedDiskPath().isEmpty());
    QCOMPARE(controller.selectedDiskSizeBytes(), qint64{0});
    QVERIFY(!controller.isStepValid(5));

    // Excluded disks cannot be selected.
    QVERIFY(!controller.selectDisk(QStringLiteral("/dev/sda")));
    QVERIFY(!controller.selectDisk(QStringLiteral("/dev/sdc")));
    QVERIFY(!controller.selectDisk(QStringLiteral("/dev/sdd")));
    QVERIFY(!controller.selectDisk(QStringLiteral("/dev/sdb1")));
    QVERIFY(controller.selectedDiskPath().isEmpty());

    // Explicit selection of eligible disk succeeds.
    QVERIFY(controller.selectDisk(QStringLiteral("/dev/sdb")));
    QCOMPARE(controller.selectedDiskPath(), QStringLiteral("/dev/sdb"));
    QCOMPARE(controller.selectedDiskSizeBytes(), qint64{53687091200});
    QVERIFY(controller.isStepValid(5));
}

void TestInstallerController::testReviewEraseGateAndBackendArguments() {
    InstallerController controller(false);
    populateValidController(controller);

    QVERIFY(controller.allStepsValid());

    // Exact-match ERASE gate.
    QVERIFY(!controller.eraseConfirmed());
    QVERIFY(!controller.canStartInstall());

    controller.setEraseConfirmation(QStringLiteral("erase"));
    QVERIFY(!controller.eraseConfirmed());
    QVERIFY(!controller.canStartInstall());
    QVERIFY(!controller.startInstall());

    controller.setEraseConfirmation(QStringLiteral(" ERASE "));
    QVERIFY(!controller.eraseConfirmed());
    QVERIFY(!controller.canStartInstall());

    controller.setEraseConfirmation(QStringLiteral("ERASE"));
    QVERIFY(controller.eraseConfirmed());
    QVERIFY(controller.canStartInstall());

    const QString tokenPath = QStringLiteral("/tmp/test-confirm.token");
    const QStringList args = controller.buildBackendArguments(tokenPath);

    auto flagValue = [&args](const QString &flag) -> QString {
        const qsizetype idx = args.indexOf(flag);
        if (idx < 0 || idx + 1 >= args.size()) {
            return {};
        }
        return args.at(idx + 1);
    };

    QVERIFY(args.contains(QStringLiteral("--yes")));
    QCOMPARE(flagValue(QStringLiteral("--confirm-file")), tokenPath);
    QCOMPARE(flagValue(QStringLiteral("--disk")), QStringLiteral("/dev/sdb"));
    QCOMPARE(flagValue(QStringLiteral("--disk-size-bytes")), QStringLiteral("53687091200"));
    QCOMPARE(flagValue(QStringLiteral("--user")), QStringLiteral("markuser"));
    QCOMPARE(flagValue(QStringLiteral("--full-name")), QStringLiteral("Mark Tester"));
    QCOMPARE(flagValue(QStringLiteral("--timezone")), QStringLiteral("Asia/Ho_Chi_Minh"));
    QCOMPARE(flagValue(QStringLiteral("--locale")), QStringLiteral("vi_VN.UTF-8"));
    QCOMPARE(flagValue(QStringLiteral("--region")), QStringLiteral("en_US.UTF-8"));
    QCOMPARE(flagValue(QStringLiteral("--date-format")), QStringLiteral("24h-dmy"));
    QCOMPARE(flagValue(QStringLiteral("--keyboard-layout")), QStringLiteral("vn"));
    QCOMPARE(flagValue(QStringLiteral("--keyboard-variant")), QStringLiteral("us"));
    QCOMPARE(flagValue(QStringLiteral("--performance-profile")), QStringLiteral("Cinematic"));
    QCOMPARE(flagValue(QStringLiteral("--filesystem")), QStringLiteral("btrfs"));
    QCOMPARE(flagValue(QStringLiteral("--hostname")), QStringLiteral("marklinux-vm"));
    QVERIFY(args.contains(QStringLiteral("--no-swap")));
    QVERIFY(args.contains(QStringLiteral("--password-stdin")));

    // Password MUST NEVER appear anywhere in argv.
    for (const QString &arg : args) {
        QVERIFY(!arg.contains(controller.password()));
    }

    // Enabling swap removes --no-swap.
    controller.setIncludeSwap(true);
    const QStringList swapArgs = controller.buildBackendArguments(tokenPath);
    QVERIFY(!swapArgs.contains(QStringLiteral("--no-swap")));
}

void TestInstallerController::testMockBackendExecutionAndFailureRecovery() {
    QTemporaryDir tempDir;
    QVERIFY(tempDir.isValid());

    const QString mockScriptPath = QDir(tempDir.path()).filePath(QStringLiteral("mock_backend.py"));
    {
        QFile script(mockScriptPath);
        QVERIFY(script.open(QIODevice::WriteOnly | QIODevice::Text));
        const QByteArray body = QByteArrayLiteral(R"PY(
import os
import stat
import sys

args = sys.argv[1:]
expected_pw = "S3cure!Pass#2026"
if any(expected_pw in a for a in args):
    print("ERROR: password leaked into argv", file=sys.stderr)
    sys.exit(2)

confirm_idx = args.index("--confirm-file") + 1
token_path = args[confirm_idx]
st = os.stat(token_path)
mode = stat.S_IMODE(st.st_mode)
if mode != 0o600:
    print(f"ERROR: unexpected token mode {oct(mode)}", file=sys.stderr)
    sys.exit(3)

with open(token_path, "r", encoding="utf-8") as fh:
    token = fh.read().strip()
if token != "ERASE":
    print("ERROR: invalid token content", file=sys.stderr)
    sys.exit(4)

password = sys.stdin.readline().rstrip("\n")
if password != expected_pw:
    print("ERROR: stdin password mismatch", file=sys.stderr)
    sys.exit(5)

if "--fail-mode" in args:
    print("10% Starting", flush=True)
    print("Simulated backend failure on target disk", file=sys.stderr, flush=True)
    sys.exit(1)

print("25% Preparing", flush=True)
print("100% Done", flush=True)
sys.exit(0)
)PY");
        QCOMPARE(script.write(body), static_cast<qint64>(body.size()));
        script.close();
    }

    InstallerController controller(false);
    populateValidController(controller);
    controller.setConfirmDir(tempDir.path());
    controller.setEraseConfirmation(QStringLiteral("ERASE"));
    controller.setBackendCommand(QStringLiteral("python3"), {mockScriptPath});

    QVERIFY(controller.startInstall());
    QTRY_COMPARE_WITH_TIMEOUT(controller.installState(), QStringLiteral("succeeded"), 5000);

    QCOMPARE(controller.installPercent(), 100);
    QCOMPARE(controller.installPhase(), QStringLiteral("Done"));
    QVERIFY(controller.installLog().contains(QStringLiteral("25% Preparing")));
    QVERIFY(controller.installLog().contains(QStringLiteral("100% Done")));
    QVERIFY(!controller.installLog().contains(controller.password()));
    QVERIFY(!controller.lastConfirmationTokenPath().isEmpty());
    QVERIFY(!QFileInfo::exists(controller.lastConfirmationTokenPath()));

    // Failure path + returnToReview recovery.
    controller.setBackendCommand(
        QStringLiteral("python3"),
        {mockScriptPath, QStringLiteral("--fail-mode")});
    QVERIFY(controller.startInstall());
    QTRY_COMPARE_WITH_TIMEOUT(controller.installState(), QStringLiteral("failed"), 5000);
    QVERIFY(controller.installError().contains(QStringLiteral("Simulated backend failure")));
    QVERIFY(!QFileInfo::exists(controller.lastConfirmationTokenPath()));

    controller.returnToReview();
    QCOMPARE(controller.installState(), QStringLiteral("idle"));
    QCOMPARE(controller.currentStep(), 6);
    QVERIFY(controller.eraseConfirmation().isEmpty());
    QVERIFY(!controller.eraseConfirmed());
}

namespace {

QByteArray sampleDualBootTopologyJson(bool includeFreeSpace = true, bool multiEfi = false) {
    const QString freeRegionsJson = includeFreeSpace
        ? QStringLiteral(R"JSON([
                {
                    "disk_path": "/dev/nvme0n1",
                    "start_sector": 209715200,
                    "end_sector": 335544319,
                    "size_bytes": 64424509440,
                    "usable_for_install": true
                }
            ])JSON")
        : QStringLiteral("[]");

    const QString extraEfiDiskJson = multiEfi
        ? QStringLiteral(R"JSON(,
            {
                "path": "/dev/sdb",
                "size_bytes": 107374182400,
                "model": "Secondary SSD",
                "pttype": "gpt",
                "is_read_only": false,
                "is_live_medium": false,
                "partitions": [
                    {
                        "path": "/dev/sdb1",
                        "parent_disk": "/dev/sdb",
                        "part_number": 1,
                        "start_sector": 2048,
                        "end_sector": 1050623,
                        "size_bytes": 536870912,
                        "fstype": "vfat",
                        "parttype": "c12a7328-f81f-11d2-ba4b-00a0c93ec93b",
                        "partuuid": "bbbb-efi-2",
                        "uuid": "2222-BBBB",
                        "label": "LINUX_ESP",
                        "partlabel": "EFI System",
                        "mountpoints": [],
                        "is_mounted": false,
                        "os_role": "efi",
                        "is_protected": true,
                        "protection_reason": "EFI System Partition is shared and never formatted.",
                        "has_windows_boot_manager": false
                    }
                ],
                "free_regions": []
            })JSON")
        : QString();

    const QString extraEfiListJson = multiEfi
        ? QStringLiteral(R"JSON(,
            {
                "path": "/dev/sdb1",
                "parent_disk": "/dev/sdb",
                "part_number": 1,
                "start_sector": 2048,
                "end_sector": 1050623,
                "size_bytes": 536870912,
                "fstype": "vfat",
                "parttype": "c12a7328-f81f-11d2-ba4b-00a0c93ec93b",
                "partuuid": "bbbb-efi-2",
                "uuid": "2222-BBBB",
                "label": "LINUX_ESP",
                "partlabel": "EFI System",
                "mountpoints": [],
                "is_mounted": false,
                "os_role": "efi",
                "is_protected": true,
                "protection_reason": "EFI System Partition is shared and never formatted.",
                "has_windows_boot_manager": false
            })JSON")
        : QString();

    const QString json = QStringLiteral(R"JSON({
        "firmware_mode": "UEFI",
        "live_medium_disk": "/dev/sda",
        "windows_detected": true,
        "windows_boot": {
            "esp_path": "/dev/nvme0n1p1",
            "esp_disk": "/dev/nvme0n1",
            "esp_uuid": "1111-AAAA",
            "bootmgfw_relpath": "/EFI/Microsoft/Boot/bootmgfw.efi"
        },
        "shrink_guidance": "Open Windows Disk Management (diskmgmt.msc) and shrink C: by at least 20 GiB.",
        "disks": [
            {
                "path": "/dev/sda",
                "size_bytes": 32212254720,
                "model": "Live ISO USB",
                "pttype": "gpt",
                "is_read_only": false,
                "is_live_medium": true,
                "partitions": [],
                "free_regions": []
            },
            {
                "path": "/dev/nvme0n1",
                "size_bytes": 512110190592,
                "model": "NVMe DualBoot SSD",
                "pttype": "gpt",
                "is_read_only": false,
                "is_live_medium": false,
                "partitions": [
                    {
                        "path": "/dev/nvme0n1p1",
                        "parent_disk": "/dev/nvme0n1",
                        "part_number": 1,
                        "start_sector": 2048,
                        "end_sector": 534527,
                        "size_bytes": 272629760,
                        "fstype": "vfat",
                        "parttype": "c12a7328-f81f-11d2-ba4b-00a0c93ec93b",
                        "partuuid": "aaaa-efi-1",
                        "uuid": "1111-AAAA",
                        "label": "SYSTEM",
                        "partlabel": "EFI system partition",
                        "mountpoints": [],
                        "is_mounted": false,
                        "os_role": "efi",
                        "is_protected": true,
                        "protection_reason": "EFI System Partition is shared and never formatted.",
                        "has_windows_boot_manager": true
                    },
                    {
                        "path": "/dev/nvme0n1p2",
                        "parent_disk": "/dev/nvme0n1",
                        "part_number": 2,
                        "start_sector": 534528,
                        "end_sector": 567295,
                        "size_bytes": 16777216,
                        "fstype": "",
                        "parttype": "e3c9e316-0b5c-4db8-817d-f92df00215ae",
                        "partuuid": "aaaa-msr-2",
                        "uuid": "",
                        "label": "",
                        "partlabel": "Microsoft reserved partition",
                        "mountpoints": [],
                        "is_mounted": false,
                        "os_role": "msr",
                        "is_protected": true,
                        "protection_reason": "Protected Microsoft Reserved (MSR) partition.",
                        "has_windows_boot_manager": false
                    },
                    {
                        "path": "/dev/nvme0n1p3",
                        "parent_disk": "/dev/nvme0n1",
                        "part_number": 3,
                        "start_sector": 567296,
                        "end_sector": 105424895,
                        "size_bytes": 53687091200,
                        "fstype": "ntfs",
                        "parttype": "ebd0a0a2-b9e5-4433-87c0-68b6b72699c7",
                        "partuuid": "aaaa-win-3",
                        "uuid": "WIN-NTFS-UUID",
                        "label": "Windows",
                        "partlabel": "Basic data partition",
                        "mountpoints": [],
                        "is_mounted": false,
                        "os_role": "windows",
                        "is_protected": true,
                        "protection_reason": "Protected Windows NTFS partition.",
                        "has_windows_boot_manager": false,
                        "fsused_bytes": 26843545600,
                        "fsavail_bytes": 26843545600,
                        "contains_existing_data": true,
                        "existing_os_hint": "Windows"
                    },
                    {
                        "path": "/dev/nvme0n1p4",
                        "parent_disk": "/dev/nvme0n1",
                        "part_number": 4,
                        "start_sector": 105424896,
                        "end_sector": 107522047,
                        "size_bytes": 1073741824,
                        "fstype": "ntfs",
                        "parttype": "de94bba4-06d1-4d40-a16a-bfd50179d6ac",
                        "partuuid": "aaaa-winre-4",
                        "uuid": "WINRE-UUID",
                        "label": "Recovery",
                        "partlabel": "Windows Recovery Environment",
                        "mountpoints": [],
                        "is_mounted": false,
                        "os_role": "windows_recovery",
                        "is_protected": true,
                        "protection_reason": "Protected Windows Recovery partition.",
                        "has_windows_boot_manager": false
                    },
                    {
                        "path": "/dev/nvme0n1p5",
                        "parent_disk": "/dev/nvme0n1",
                        "part_number": 5,
                        "start_sector": 107522048,
                        "end_sector": 170436607,
                        "size_bytes": 32212254720,
                        "fstype": "ext4",
                        "parttype": "0fc63daf-8483-4772-8e79-3d69d8477de4",
                        "partuuid": "aaaa-linux-5",
                        "uuid": "LINUX-ROOT-UUID",
                        "label": "LinuxRoot",
                        "partlabel": "Linux filesystem",
                        "mountpoints": [],
                        "is_mounted": false,
                        "os_role": "linux",
                        "is_protected": false,
                        "protection_reason": "",
                        "has_windows_boot_manager": false
                    },
                    {
                        "path": "/dev/nvme0n1p6",
                        "parent_disk": "/dev/nvme0n1",
                        "part_number": 6,
                        "start_sector": 170436608,
                        "end_sector": 191408127,
                        "size_bytes": 10737418240,
                        "fstype": "ext4",
                        "parttype": "0fc63daf-8483-4772-8e79-3d69d8477de4",
                        "partuuid": "aaaa-small-6",
                        "uuid": "SMALL-HOME-UUID",
                        "label": "LinuxHome",
                        "partlabel": "Linux home",
                        "mountpoints": [],
                        "is_mounted": false,
                        "os_role": "linux",
                        "is_protected": false,
                        "protection_reason": "",
                        "has_windows_boot_manager": false
                    },
                    {
                        "path": "/dev/nvme0n1p7",
                        "parent_disk": "/dev/nvme0n1",
                        "part_number": 7,
                        "start_sector": 191408128,
                        "end_sector": 209715199,
                        "size_bytes": 26843545600,
                        "fstype": "ext4",
                        "parttype": "0fc63daf-8483-4772-8e79-3d69d8477de4",
                        "partuuid": "aaaa-mounted-7",
                        "uuid": "MOUNTED-UUID",
                        "label": "MountedData",
                        "partlabel": "Mounted partition",
                        "mountpoints": ["/mnt/data"],
                        "is_mounted": true,
                        "os_role": "linux",
                        "is_protected": false,
                        "protection_reason": "",
                        "has_windows_boot_manager": false
                    }
                ],
                "free_regions": %1
            }%2
        ],
        "efi_partitions": [
            {
                "path": "/dev/nvme0n1p1",
                "parent_disk": "/dev/nvme0n1",
                "part_number": 1,
                "start_sector": 2048,
                "end_sector": 534527,
                "size_bytes": 272629760,
                "fstype": "vfat",
                "parttype": "c12a7328-f81f-11d2-ba4b-00a0c93ec93b",
                "partuuid": "aaaa-efi-1",
                "uuid": "1111-AAAA",
                "label": "SYSTEM",
                "partlabel": "EFI system partition",
                "mountpoints": [],
                "is_mounted": false,
                "os_role": "efi",
                "is_protected": true,
                "protection_reason": "EFI System Partition is shared and never formatted.",
                "has_windows_boot_manager": true
            }%3
        ]
    })JSON").arg(freeRegionsJson, extraEfiDiskJson, extraEfiListJson);

    return json.toUtf8();
}

void populateIdentityFields(InstallerController &controller) {
    controller.setFullName(QStringLiteral("Mark DualBoot"));
    controller.setUsername(QStringLiteral("markdual"));
    controller.setHostname(QStringLiteral("marklinux-dual"));
    controller.setPassword(QStringLiteral("DualB00t!2026"));
    controller.setConfirmPassword(QStringLiteral("DualB00t!2026"));
}

}  // namespace

void TestInstallerController::testParseStorageTopologyJson() {
    const StorageTopologyResult topology =
        SystemCatalog::parseStorageTopologyJson(sampleDualBootTopologyJson(true, false));

    QVERIFY(topology.error.isEmpty());
    QCOMPARE(topology.firmwareMode, QStringLiteral("UEFI"));
    QCOMPARE(topology.liveMediumDisk, QStringLiteral("/dev/sda"));
    QVERIFY(topology.windowsDetected);
    QCOMPARE(topology.windowsBoot.espPath, QStringLiteral("/dev/nvme0n1p1"));
    QCOMPARE(topology.windowsBoot.espDisk, QStringLiteral("/dev/nvme0n1"));
    QCOMPARE(topology.windowsBoot.espUuid, QStringLiteral("1111-AAAA"));
    QCOMPARE(topology.windowsBoot.bootmgfwRelpath, QStringLiteral("/EFI/Microsoft/Boot/bootmgfw.efi"));
    QVERIFY(topology.shrinkGuidance.contains(QStringLiteral("diskmgmt.msc")));
    QCOMPARE(topology.disks.size(), qsizetype{2});
    QCOMPARE(topology.efiPartitions.size(), qsizetype{1});

    const TopologyDiskEntry &nvme = topology.disks.at(0);
    QCOMPARE(nvme.path, QStringLiteral("/dev/nvme0n1"));
    QCOMPARE(nvme.partitions.size(), qsizetype{7});
    QCOMPARE(nvme.freeRegions.size(), qsizetype{1});
    QVERIFY(nvme.freeRegions.at(0).usableForInstall);

    // Partition path validator checks.
    QVERIFY(SystemCatalog::isValidPartitionPath(QStringLiteral("/dev/nvme0n1p5")));
    QVERIFY(SystemCatalog::isValidPartitionPath(QStringLiteral("/dev/sdb1")));
    QVERIFY(SystemCatalog::isValidPartitionPath(QStringLiteral("/dev/vda2")));
    QVERIFY(!SystemCatalog::isValidPartitionPath(QStringLiteral("/dev/sdb")));
    QVERIFY(!SystemCatalog::isValidPartitionPath(QStringLiteral("/dev/nvme0n1")));
    QVERIFY(!SystemCatalog::isValidPartitionPath(QStringLiteral("../etc/passwd")));
}

void TestInstallerController::testDualBootAlongsideModeValidationAndShrinkGuidance() {
    InstallerController controller(false);
    populateIdentityFields(controller);

    // Case 1: No free space -> shrink guidance shown in validation error.
    controller.loadStorageTopologyJsonForTest(sampleDualBootTopologyJson(false, false));
    QVERIFY(controller.windowsDetected());
    QCOMPARE(controller.windowsEspPath(), QStringLiteral("/dev/nvme0n1p1"));
    QCOMPARE(controller.selectedEfiPartition(), QStringLiteral("/dev/nvme0n1p1"));
    QVERIFY(controller.selectInstallMode(QStringLiteral("alongside")));
    QCOMPARE(controller.expectedConfirmationWord(), QStringLiteral("INSTALL"));
    QVERIFY(!controller.isStepValid(5));
    QVERIFY(controller.storageValidationError().contains(QStringLiteral("diskmgmt.msc")));

    // Case 2: Usable free space >= 20 GiB present -> requires explicit selection.
    controller.loadStorageTopologyJsonForTest(sampleDualBootTopologyJson(true, false));
    QCOMPARE(controller.availableFreeRegions().size(), qsizetype{1});
    QVERIFY(!controller.isStepValid(5));

    QVERIFY(controller.selectFreeRegion(QStringLiteral("/dev/nvme0n1"), 209715200, 64424509440LL));
    QVERIFY(controller.isStepValid(5));
    QVERIFY(controller.allStepsValid());

    // Confirmation gate accepts INSTALL (and ERASE) in dual-boot modes.
    QVERIFY(!controller.eraseConfirmed());
    controller.setEraseConfirmation(QStringLiteral("INSTALL"));
    QVERIFY(controller.eraseConfirmed());
    QVERIFY(controller.canStartInstall());

    const QStringList args = controller.buildBackendArguments(QStringLiteral("/tmp/confirm.token"));
    auto flagValue = [&args](const QString &flag) -> QString {
        const qsizetype idx = args.indexOf(flag);
        return (idx >= 0 && idx + 1 < args.size()) ? args.at(idx + 1) : QString();
    };
    QCOMPARE(flagValue(QStringLiteral("--install-mode")), QStringLiteral("alongside"));
    QCOMPARE(flagValue(QStringLiteral("--disk")), QStringLiteral("/dev/nvme0n1"));
    QCOMPARE(flagValue(QStringLiteral("--efi-partition")), QStringLiteral("/dev/nvme0n1p1"));
    QCOMPARE(flagValue(QStringLiteral("--free-start-sector")), QStringLiteral("209715200"));
    QCOMPARE(flagValue(QStringLiteral("--expected-efi-uuid")), QStringLiteral("1111-AAAA"));
    QCOMPARE(flagValue(QStringLiteral("--windows-esp-uuid")), QStringLiteral("1111-AAAA"));
    QVERIFY(!args.contains(QStringLiteral("--root-partition")));
}

void TestInstallerController::testDualBootExistingPartitionModeAndProtectionGuards() {
    InstallerController controller(false);
    populateIdentityFields(controller);
    controller.loadStorageTopologyJsonForTest(sampleDualBootTopologyJson(false, false));

    QVERIFY(controller.selectInstallMode(QStringLiteral("existing_partition")));
    QVERIFY(!controller.isStepValid(5));

    // Reject protected Windows NTFS, MSR, WinRE, EFI, mounted, and undersized partitions.
    QVERIFY(!controller.selectRootPartition(QStringLiteral("/dev/nvme0n1p1")));  // EFI
    QVERIFY(!controller.selectRootPartition(QStringLiteral("/dev/nvme0n1p2")));  // MSR
    QVERIFY(!controller.selectRootPartition(QStringLiteral("/dev/nvme0n1p3")));  // Windows NTFS
    QVERIFY(!controller.selectRootPartition(QStringLiteral("/dev/nvme0n1p4")));  // WinRE
    QVERIFY(!controller.selectRootPartition(QStringLiteral("/dev/nvme0n1p6")));  // < 20 GiB
    QVERIFY(!controller.selectRootPartition(QStringLiteral("/dev/nvme0n1p7")));  // Mounted
    QVERIFY(controller.selectedRootPartition().isEmpty());

    // Eligible >= 20 GiB unmounted Linux partition succeeds.
    QVERIFY(controller.selectRootPartition(QStringLiteral("/dev/nvme0n1p5")));
    QCOMPARE(controller.selectedRootPartition(), QStringLiteral("/dev/nvme0n1p5"));
    QCOMPARE(controller.selectedDiskPath(), QStringLiteral("/dev/nvme0n1"));
    QVERIFY(controller.isStepValid(5));

    const QStringList args = controller.buildBackendArguments(QStringLiteral("/tmp/confirm.token"));
    auto flagValue = [&args](const QString &flag) -> QString {
        const qsizetype idx = args.indexOf(flag);
        return (idx >= 0 && idx + 1 < args.size()) ? args.at(idx + 1) : QString();
    };
    QCOMPARE(flagValue(QStringLiteral("--install-mode")), QStringLiteral("existing_partition"));
    QCOMPARE(flagValue(QStringLiteral("--disk")), QStringLiteral("/dev/nvme0n1"));
    QCOMPARE(flagValue(QStringLiteral("--root-partition")), QStringLiteral("/dev/nvme0n1p5"));
    QCOMPARE(flagValue(QStringLiteral("--efi-partition")), QStringLiteral("/dev/nvme0n1p1"));
    QCOMPARE(flagValue(QStringLiteral("--expected-root-partuuid")), QStringLiteral("aaaa-linux-5"));
    QCOMPARE(flagValue(QStringLiteral("--expected-efi-uuid")), QStringLiteral("1111-AAAA"));
    QCOMPARE(flagValue(QStringLiteral("--windows-esp-uuid")), QStringLiteral("1111-AAAA"));
}

void TestInstallerController::testDualBootManualModeWithHomeAndMultiEfiSelection() {
    InstallerController controller(false);
    populateIdentityFields(controller);
    controller.loadStorageTopologyJsonForTest(sampleDualBootTopologyJson(false, true));

    // Multiple EFI partitions -> MUST NOT auto-select an ESP!
    QCOMPARE(controller.availableEfiPartitions().size(), qsizetype{2});
    QVERIFY(controller.selectedEfiPartition().isEmpty());

    QVERIFY(controller.selectInstallMode(QStringLiteral("manual")));
    QVERIFY(controller.selectRootPartition(QStringLiteral("/dev/nvme0n1p5")));
    // Still invalid until an EFI partition is explicitly chosen.
    QVERIFY(!controller.isStepValid(5));
    QVERIFY(controller.storageValidationError().contains(QStringLiteral("EFI"), Qt::CaseInsensitive));

    QVERIFY(controller.selectEfiPartition(QStringLiteral("/dev/sdb1")));
    QVERIFY(controller.isStepValid(5));

    // Assign optional /home partition (formatHome defaults to false).
    QVERIFY(!controller.formatHome());
    QVERIFY(!controller.selectHomePartition(QStringLiteral("/dev/nvme0n1p5")));  // Same as root -> rejected
    QVERIFY(!controller.selectHomePartition(QStringLiteral("/dev/nvme0n1p3")));  // Protected Windows -> rejected
    QVERIFY(!controller.selectHomePartition(QStringLiteral("/dev/nvme0n1p7")));  // Mounted -> rejected
    QVERIFY(controller.selectHomePartition(QStringLiteral("/dev/nvme0n1p6")));
    QVERIFY(controller.isStepValid(5));

    const QStringList argsPreserveHome = controller.buildBackendArguments(QStringLiteral("/tmp/confirm.token"));
    auto flagValue = [](const QStringList &args, const QString &flag) -> QString {
        const qsizetype idx = args.indexOf(flag);
        return (idx >= 0 && idx + 1 < args.size()) ? args.at(idx + 1) : QString();
    };
    QCOMPARE(flagValue(argsPreserveHome, QStringLiteral("--install-mode")), QStringLiteral("manual"));
    QCOMPARE(flagValue(argsPreserveHome, QStringLiteral("--root-partition")), QStringLiteral("/dev/nvme0n1p5"));
    QCOMPARE(flagValue(argsPreserveHome, QStringLiteral("--efi-partition")), QStringLiteral("/dev/sdb1"));
    QCOMPARE(flagValue(argsPreserveHome, QStringLiteral("--home-partition")), QStringLiteral("/dev/nvme0n1p6"));
    QCOMPARE(flagValue(argsPreserveHome, QStringLiteral("--expected-efi-uuid")), QStringLiteral("2222-BBBB"));
    QVERIFY(!argsPreserveHome.contains(QStringLiteral("--format-home")));

    controller.setFormatHome(true);
    const QStringList argsFormatHome = controller.buildBackendArguments(QStringLiteral("/tmp/confirm.token"));
    QVERIFY(argsFormatHome.contains(QStringLiteral("--format-home")));

    // Backward compatibility: switching back to erase_disk omits --install-mode and dual-boot flags.
    QVERIFY(controller.selectInstallMode(QStringLiteral("erase_disk")));
    QCOMPARE(controller.expectedConfirmationWord(), QStringLiteral("ERASE"));
    QVERIFY(controller.selectDisk(QStringLiteral("/dev/nvme0n1")));
    const QStringList eraseArgs = controller.buildBackendArguments(QStringLiteral("/tmp/confirm.token"));
    QVERIFY(!eraseArgs.contains(QStringLiteral("--install-mode")));
    QVERIFY(!eraseArgs.contains(QStringLiteral("--efi-partition")));
    QVERIFY(!eraseArgs.contains(QStringLiteral("--root-partition")));
    QVERIFY(!eraseArgs.contains(QStringLiteral("--home-partition")));
}

void TestInstallerController::testHierarchicalTopologyDisksAndFsUsage() {
    InstallerController controller(false);
    controller.loadStorageTopologyJsonForTest(sampleDualBootTopologyJson(true, false));

    // Live medium (/dev/sda) is excluded from topologyDisks; only writable non-live /dev/nvme0n1 remains.
    const QVariantList disks = controller.topologyDisks();
    QCOMPARE(disks.size(), qsizetype{1});

    const QVariantMap nvme = disks.at(0).toMap();
    QCOMPARE(nvme.value(QStringLiteral("path")).toString(), QStringLiteral("/dev/nvme0n1"));
    QCOMPARE(nvme.value(QStringLiteral("model")).toString(), QStringLiteral("NVMe DualBoot SSD"));
    QCOMPARE(nvme.value(QStringLiteral("pttype")).toString(), QStringLiteral("gpt"));
    QVERIFY(nvme.value(QStringLiteral("isGpt")).toBool());

    const QVariantList parts = nvme.value(QStringLiteral("partitions")).toList();
    QCOMPARE(parts.size(), qsizetype{7});

    // Partition #3 is Windows with osRole == "windows", fsUsed/fsAvail, containsExistingData, existingOsHint.
    const QVariantMap winPart = parts.at(2).toMap();
    QCOMPARE(winPart.value(QStringLiteral("path")).toString(), QStringLiteral("/dev/nvme0n1p3"));
    QCOMPARE(winPart.value(QStringLiteral("osRole")).toString(), QStringLiteral("windows"));
    QCOMPARE(winPart.value(QStringLiteral("existingOsHint")).toString(), QStringLiteral("Windows"));
    QVERIFY(winPart.value(QStringLiteral("containsExistingData")).toBool());
    QVERIFY(!winPart.value(QStringLiteral("fsUsedDisplay")).toString().isEmpty());
    QVERIFY(!winPart.value(QStringLiteral("fsAvailDisplay")).toString().isEmpty());
    QVERIFY(winPart.value(QStringLiteral("isProtected")).toBool());
    QVERIFY(!winPart.value(QStringLiteral("eligibleForRoot")).toBool());

    // Partition #7 is mounted -> mountpointsDisplay populated.
    const QVariantMap mountedPart = parts.at(6).toMap();
    QCOMPARE(mountedPart.value(QStringLiteral("mountpointsDisplay")).toString(), QStringLiteral("/mnt/data"));
    QVERIFY(mountedPart.value(QStringLiteral("isMounted")).toBool());

    // Nested freeRegions present on the disk.
    const QVariantList freeRegions = nvme.value(QStringLiteral("freeRegions")).toList();
    QCOMPARE(freeRegions.size(), qsizetype{1});
    QVERIFY(freeRegions.at(0).toMap().value(QStringLiteral("usableForInstall")).toBool());
}

void TestInstallerController::testPureLinuxOsDataSeparationWorkflow() {
    const QByteArray pureLinuxJson = QByteArrayLiteral(R"JSON({
        "firmware_mode": "UEFI",
        "live_medium_disk": "/dev/sda",
        "windows_detected": false,
        "windows_boot": null,
        "shrink_guidance": "No unallocated space >= 20 GiB found. Prepare at least 20 GiB of unallocated GPT space using GParted.",
        "disks": [
            {
                "path": "/dev/nvme0n1",
                "size_bytes": 512110190592,
                "model": "Linux Workstation NVMe",
                "pttype": "gpt",
                "is_read_only": false,
                "is_live_medium": false,
                "partitions": [
                    {
                        "path": "/dev/nvme0n1p1",
                        "parent_disk": "/dev/nvme0n1",
                        "part_number": 1,
                        "start_sector": 2048,
                        "end_sector": 1050623,
                        "size_bytes": 536870912,
                        "fstype": "vfat",
                        "parttype": "c12a7328-f81f-11d2-ba4b-00a0c93ec93b",
                        "partuuid": "linux-efi-1",
                        "uuid": "ABCD-1234",
                        "label": "EFI",
                        "partlabel": "EFI System Partition",
                        "mountpoints": [],
                        "is_mounted": false,
                        "os_role": "efi",
                        "is_protected": true,
                        "protection_reason": "EFI System Partition is preserved and never formatted.",
                        "has_windows_boot_manager": false,
                        "fsused_bytes": 41943040,
                        "fsavail_bytes": 494927872,
                        "contains_existing_data": true,
                        "existing_os_hint": "EFI System"
                    },
                    {
                        "path": "/dev/nvme0n1p2",
                        "parent_disk": "/dev/nvme0n1",
                        "part_number": 2,
                        "start_sector": 1050624,
                        "end_sector": 210765823,
                        "size_bytes": 107374182400,
                        "fstype": "ext4",
                        "parttype": "0fc63daf-8483-4772-8e79-3d69d8477de4",
                        "partuuid": "linux-data-2",
                        "uuid": "DATA-UUID-2",
                        "label": "DATA",
                        "partlabel": "Personal Data",
                        "mountpoints": [],
                        "is_mounted": false,
                        "os_role": "data",
                        "is_protected": false,
                        "protection_reason": "",
                        "has_windows_boot_manager": false,
                        "fsused_bytes": 53687091200,
                        "fsavail_bytes": 53687091200,
                        "contains_existing_data": true,
                        "existing_os_hint": "Data partition"
                    },
                    {
                        "path": "/dev/nvme0n1p3",
                        "parent_disk": "/dev/nvme0n1",
                        "part_number": 3,
                        "start_sector": 210765824,
                        "end_sector": 336594943,
                        "size_bytes": 64424509440,
                        "fstype": "",
                        "parttype": "0fc63daf-8483-4772-8e79-3d69d8477de4",
                        "partuuid": "mark-os-3",
                        "uuid": "",
                        "label": "MARK_OS",
                        "partlabel": "Mark Linux Root",
                        "mountpoints": [],
                        "is_mounted": false,
                        "os_role": "unformatted",
                        "is_protected": false,
                        "protection_reason": "",
                        "has_windows_boot_manager": false,
                        "fsused_bytes": null,
                        "fsavail_bytes": null,
                        "contains_existing_data": false,
                        "existing_os_hint": ""
                    }
                ],
                "free_regions": []
            }
        ],
        "efi_partitions": [
            {
                "path": "/dev/nvme0n1p1",
                "parent_disk": "/dev/nvme0n1",
                "part_number": 1,
                "start_sector": 2048,
                "end_sector": 1050623,
                "size_bytes": 536870912,
                "fstype": "vfat",
                "parttype": "c12a7328-f81f-11d2-ba4b-00a0c93ec93b",
                "partuuid": "linux-efi-1",
                "uuid": "ABCD-1234",
                "label": "EFI",
                "partlabel": "EFI System Partition",
                "mountpoints": [],
                "is_mounted": false,
                "os_role": "efi",
                "is_protected": true,
                "protection_reason": "EFI System Partition is preserved and never formatted.",
                "has_windows_boot_manager": false
            }
        ]
    })JSON");

    InstallerController controller(false);
    populateIdentityFields(controller);
    controller.loadStorageTopologyJsonForTest(pureLinuxJson);

    // Pure Linux topology automatically defaults to Mode A (existing_partition) with no Windows detected.
    QCOMPARE(controller.installMode(), QStringLiteral("existing_partition"));
    QVERIFY(!controller.windowsDetected());
    QCOMPARE(controller.selectedEfiPartition(), QStringLiteral("/dev/nvme0n1p1"));
    QVERIFY(!controller.isStepValid(5));

    // Select dedicated partition /dev/nvme0n1p3 for root (/).
    QVERIFY(controller.selectRootPartition(QStringLiteral("/dev/nvme0n1p3")));
    QVERIFY(controller.isStepValid(5));
    QCOMPARE(controller.selectedRootPartitionInfo().value(QStringLiteral("path")).toString(),
             QStringLiteral("/dev/nvme0n1p3"));

    // Verify exact modified vs untouched partition accounting.
    const QVariantList modified = controller.modifiedPartitions();
    const QVariantList untouched = controller.untouchedPartitions();
    QCOMPARE(modified.size(), qsizetype{1});
    QCOMPARE(modified.at(0).toMap().value(QStringLiteral("path")).toString(), QStringLiteral("/dev/nvme0n1p3"));
    QCOMPARE(untouched.size(), qsizetype{2});
    QCOMPARE(untouched.at(0).toMap().value(QStringLiteral("path")).toString(), QStringLiteral("/dev/nvme0n1p1"));
    QCOMPARE(untouched.at(1).toMap().value(QStringLiteral("path")).toString(), QStringLiteral("/dev/nvme0n1p2"));

    // OS-neutral summaries without Windows or dual-boot phrasing.
    QVERIFY(!controller.bootloaderSummary().contains(QStringLiteral("Windows"), Qt::CaseInsensitive));
    QVERIFY(!controller.destructiveSummaryText().contains(QStringLiteral("Windows"), Qt::CaseInsensitive));
    QVERIFY(!controller.destructiveSummaryText().contains(QStringLiteral("dual-boot"), Qt::CaseInsensitive));

    // Backend arguments emit --install-mode existing_partition and NO --windows-esp-uuid.
    const QStringList args = controller.buildBackendArguments(QStringLiteral("/tmp/confirm.token"));
    auto flagValue = [&args](const QString &flag) -> QString {
        const qsizetype idx = args.indexOf(flag);
        return (idx >= 0 && idx + 1 < args.size()) ? args.at(idx + 1) : QString();
    };
    QCOMPARE(flagValue(QStringLiteral("--install-mode")), QStringLiteral("existing_partition"));
    QCOMPARE(flagValue(QStringLiteral("--root-partition")), QStringLiteral("/dev/nvme0n1p3"));
    QCOMPARE(flagValue(QStringLiteral("--efi-partition")), QStringLiteral("/dev/nvme0n1p1"));
    QCOMPARE(flagValue(QStringLiteral("--expected-root-partuuid")), QStringLiteral("mark-os-3"));
    QCOMPARE(flagValue(QStringLiteral("--expected-efi-uuid")), QStringLiteral("ABCD-1234"));
    QVERIFY(!args.contains(QStringLiteral("--windows-esp-uuid")));
}

void TestInstallerController::testUnallocatedModeValidationAndBackendArgs() {
    InstallerController controller(false);
    populateIdentityFields(controller);
    controller.loadStorageTopologyJsonForTest(sampleDualBootTopologyJson(true, false));

    QVERIFY(controller.selectInstallMode(QStringLiteral("unallocated")));
    QCOMPARE(controller.expectedConfirmationWord(), QStringLiteral("INSTALL"));
    QVERIFY(!controller.isStepValid(5));
    QVERIFY(!controller.storageValidationError().contains(QStringLiteral("Windows"), Qt::CaseInsensitive));

    QVERIFY(controller.selectFreeRegion(QStringLiteral("/dev/nvme0n1"), 209715200, 64424509440LL));
    QVERIFY(controller.isStepValid(5));
    QVERIFY(controller.allStepsValid());

    // In unallocated mode, 1 new partition entry is modified and all 7 existing partitions remain untouched.
    QCOMPARE(controller.modifiedPartitions().size(), qsizetype{1});
    QCOMPARE(controller.untouchedPartitions().size(), qsizetype{7});

    const QStringList args = controller.buildBackendArguments(QStringLiteral("/tmp/confirm.token"));
    auto flagValue = [&args](const QString &flag) -> QString {
        const qsizetype idx = args.indexOf(flag);
        return (idx >= 0 && idx + 1 < args.size()) ? args.at(idx + 1) : QString();
    };
    QCOMPARE(flagValue(QStringLiteral("--install-mode")), QStringLiteral("unallocated"));
    QCOMPARE(flagValue(QStringLiteral("--disk")), QStringLiteral("/dev/nvme0n1"));
    QCOMPARE(flagValue(QStringLiteral("--efi-partition")), QStringLiteral("/dev/nvme0n1p1"));
    QCOMPARE(flagValue(QStringLiteral("--free-start-sector")), QStringLiteral("209715200"));
    QVERIFY(!args.contains(QStringLiteral("--root-partition")));
}

void TestInstallerController::testModeSwitchToEraseDiskClearsPreselectedDisk() {
    InstallerController controller(false);
    populateIdentityFields(controller);
    controller.loadStorageTopologyJsonForTest(sampleDualBootTopologyJson(true, false));

    // Selecting a partition in Dedicated Partition mode populates parent disk metadata.
    QVERIFY(controller.selectInstallMode(QStringLiteral("existing_partition")));
    QVERIFY(controller.selectRootPartition(QStringLiteral("/dev/nvme0n1p5")));
    QCOMPARE(controller.selectedDiskPath(), QStringLiteral("/dev/nvme0n1"));
    QVERIFY(controller.isStepValid(5));

    // Switching into erase_disk MUST clear selectedDiskPath so whole-disk erasure is never pre-selected.
    QVERIFY(controller.selectInstallMode(QStringLiteral("erase_disk")));
    QVERIFY(controller.selectedDiskPath().isEmpty());
    QCOMPARE(controller.selectedDiskSizeBytes(), qint64{0});
    QVERIFY(controller.selectedDiskModel().isEmpty());
    QCOMPARE(controller.expectedConfirmationWord(), QStringLiteral("ERASE"));
    QVERIFY(!controller.isStepValid(5));

    // Switching back to existing_partition re-syncs parent disk metadata for the still-selected root partition.
    QVERIFY(controller.selectInstallMode(QStringLiteral("existing_partition")));
    QCOMPARE(controller.selectedDiskPath(), QStringLiteral("/dev/nvme0n1"));
    QVERIFY(controller.isStepValid(5));

    // Switching from unallocated mode into erase_disk also clears selectedDiskPath and free region selection.
    QVERIFY(controller.selectInstallMode(QStringLiteral("unallocated")));
    QVERIFY(controller.selectFreeRegion(QStringLiteral("/dev/nvme0n1"), 209715200, 64424509440LL));
    QCOMPARE(controller.selectedDiskPath(), QStringLiteral("/dev/nvme0n1"));
    QVERIFY(controller.selectInstallMode(QStringLiteral("erase_disk")));
    QVERIFY(controller.selectedDiskPath().isEmpty());
    QCOMPARE(controller.selectedFreeSizeBytes(), qint64{0});
    QVERIFY(!controller.isStepValid(5));
}

void TestInstallerController::testMissingEfiPartitionBlocksPartitionModes() {
    const QByteArray noEfiJson = QByteArrayLiteral(R"JSON({
        "firmware_mode": "UEFI",
        "live_medium_disk": "/dev/sda",
        "windows_detected": false,
        "windows_boot": null,
        "shrink_guidance": "",
        "disks": [
            {
                "path": "/dev/nvme0n1",
                "size_bytes": 256060514304,
                "model": "No-EFI Test NVMe",
                "pttype": "gpt",
                "is_read_only": false,
                "is_live_medium": false,
                "partitions": [
                    {
                        "path": "/dev/nvme0n1p1",
                        "parent_disk": "/dev/nvme0n1",
                        "part_number": 1,
                        "start_sector": 2048,
                        "end_sector": 104859647,
                        "size_bytes": 53687091200,
                        "fstype": "ext4",
                        "parttype": "0fc63daf-8483-4772-8e79-3d69d8477de4",
                        "partuuid": "noefi-root-1",
                        "uuid": "NOEFI-ROOT-UUID",
                        "label": "LinuxRoot",
                        "partlabel": "Linux root",
                        "mountpoints": [],
                        "is_mounted": false,
                        "os_role": "linux",
                        "is_protected": false,
                        "protection_reason": "",
                        "has_windows_boot_manager": false
                    }
                ],
                "free_regions": [
                    {
                        "disk_path": "/dev/nvme0n1",
                        "start_sector": 104859648,
                        "end_sector": 230688767,
                        "size_bytes": 64424509440,
                        "usable_for_install": true
                    }
                ]
            }
        ],
        "efi_partitions": []
    })JSON");

    InstallerController controller(false);
    populateIdentityFields(controller);
    controller.loadStorageTopologyJsonForTest(noEfiJson);

    QVERIFY(controller.availableEfiPartitions().isEmpty());
    QVERIFY(controller.selectedEfiPartition().isEmpty());

    // existing_partition blocked without EFI
    QVERIFY(controller.selectInstallMode(QStringLiteral("existing_partition")));
    QVERIFY(controller.selectRootPartition(QStringLiteral("/dev/nvme0n1p1")));
    QVERIFY(!controller.isStepValid(5));
    QVERIFY(controller.storageValidationError().contains(QStringLiteral("EFI"), Qt::CaseInsensitive));

    // manual blocked without EFI
    QVERIFY(controller.selectInstallMode(QStringLiteral("manual")));
    QVERIFY(!controller.isStepValid(5));
    QVERIFY(controller.storageValidationError().contains(QStringLiteral("EFI"), Qt::CaseInsensitive));

    // unallocated blocked without EFI
    QVERIFY(controller.selectInstallMode(QStringLiteral("unallocated")));
    QVERIFY(controller.selectFreeRegion(QStringLiteral("/dev/nvme0n1"), 104859648, 64424509440LL));
    QVERIFY(!controller.isStepValid(5));
    QVERIFY(controller.storageValidationError().contains(QStringLiteral("EFI"), Qt::CaseInsensitive));
}

void TestInstallerController::testManualModeUnformattedAndSwapHomeGuards() {
    const QByteArray manualHomeJson = QByteArrayLiteral(R"JSON({
        "firmware_mode": "UEFI",
        "live_medium_disk": "/dev/sda",
        "windows_detected": false,
        "windows_boot": null,
        "shrink_guidance": "",
        "disks": [
            {
                "path": "/dev/nvme0n1",
                "size_bytes": 256060514304,
                "model": "Manual Home Guard SSD",
                "pttype": "gpt",
                "is_read_only": false,
                "is_live_medium": false,
                "partitions": [
                    {
                        "path": "/dev/nvme0n1p1",
                        "parent_disk": "/dev/nvme0n1",
                        "part_number": 1,
                        "start_sector": 2048,
                        "end_sector": 1050623,
                        "size_bytes": 536870912,
                        "fstype": "vfat",
                        "parttype": "c12a7328-f81f-11d2-ba4b-00a0c93ec93b",
                        "partuuid": "homeguard-efi-1",
                        "uuid": "EFI-1111",
                        "label": "EFI",
                        "partlabel": "EFI",
                        "mountpoints": [],
                        "is_mounted": false,
                        "os_role": "efi",
                        "is_protected": true,
                        "protection_reason": "EFI System Partition is preserved.",
                        "has_windows_boot_manager": false
                    },
                    {
                        "path": "/dev/nvme0n1p2",
                        "parent_disk": "/dev/nvme0n1",
                        "part_number": 2,
                        "start_sector": 1050624,
                        "end_sector": 84936703,
                        "size_bytes": 42949672960,
                        "fstype": "ext4",
                        "parttype": "0fc63daf-8483-4772-8e79-3d69d8477de4",
                        "partuuid": "homeguard-root-2",
                        "uuid": "ROOT-2222",
                        "label": "Root",
                        "partlabel": "Root",
                        "mountpoints": [],
                        "is_mounted": false,
                        "os_role": "linux",
                        "is_protected": false,
                        "protection_reason": "",
                        "has_windows_boot_manager": false
                    },
                    {
                        "path": "/dev/nvme0n1p3",
                        "parent_disk": "/dev/nvme0n1",
                        "part_number": 3,
                        "start_sector": 84936704,
                        "end_sector": 105908223,
                        "size_bytes": 10737418240,
                        "fstype": "",
                        "parttype": "0fc63daf-8483-4772-8e79-3d69d8477de4",
                        "partuuid": "homeguard-raw-3",
                        "uuid": "",
                        "label": "",
                        "partlabel": "Raw Partition",
                        "mountpoints": [],
                        "is_mounted": false,
                        "os_role": "unformatted",
                        "is_protected": false,
                        "protection_reason": "",
                        "has_windows_boot_manager": false
                    },
                    {
                        "path": "/dev/nvme0n1p4",
                        "parent_disk": "/dev/nvme0n1",
                        "part_number": 4,
                        "start_sector": 105908224,
                        "end_sector": 114296831,
                        "size_bytes": 4294967296,
                        "fstype": "swap",
                        "parttype": "0657fd6d-a4ab-43c4-84e5-0933c84b4f4f",
                        "partuuid": "homeguard-swap-4",
                        "uuid": "SWAP-4444",
                        "label": "SWAP",
                        "partlabel": "Linux swap",
                        "mountpoints": [],
                        "is_mounted": false,
                        "os_role": "swap",
                        "is_protected": false,
                        "protection_reason": "",
                        "has_windows_boot_manager": false
                    }
                ],
                "free_regions": []
            }
        ],
        "efi_partitions": [
            {
                "path": "/dev/nvme0n1p1",
                "parent_disk": "/dev/nvme0n1",
                "part_number": 1,
                "start_sector": 2048,
                "end_sector": 1050623,
                "size_bytes": 536870912,
                "fstype": "vfat",
                "parttype": "c12a7328-f81f-11d2-ba4b-00a0c93ec93b",
                "partuuid": "homeguard-efi-1",
                "uuid": "EFI-1111",
                "label": "EFI",
                "partlabel": "EFI",
                "mountpoints": [],
                "is_mounted": false,
                "os_role": "efi",
                "is_protected": true,
                "protection_reason": "EFI System Partition is preserved.",
                "has_windows_boot_manager": false
            }
        ]
    })JSON");

    InstallerController controller(false);
    populateIdentityFields(controller);
    controller.loadStorageTopologyJsonForTest(manualHomeJson);

    QVERIFY(controller.selectInstallMode(QStringLiteral("manual")));
    QVERIFY(controller.selectRootPartition(QStringLiteral("/dev/nvme0n1p2")));
    QVERIFY(controller.isStepValid(5));

    // Unformatted /home with formatHome=false -> rejected.
    QVERIFY(!controller.formatHome());
    QVERIFY(controller.selectHomePartition(QStringLiteral("/dev/nvme0n1p3")));
    QVERIFY(!controller.isStepValid(5));
    QVERIFY(controller.storageValidationError().contains(QStringLiteral("unformatted"), Qt::CaseInsensitive));

    // Enabling formatHome=true accepts non-protected unformatted /home.
    controller.setFormatHome(true);
    QVERIFY(controller.isStepValid(5));

    // Swap /home with formatHome=false -> rejected.
    controller.setFormatHome(false);
    QVERIFY(controller.selectHomePartition(QStringLiteral("/dev/nvme0n1p4")));
    QVERIFY(!controller.isStepValid(5));
    QVERIFY(controller.storageValidationError().contains(QStringLiteral("swap"), Qt::CaseInsensitive));

    // Enabling formatHome=true accepts non-protected swap partition as formatted /home.
    controller.setFormatHome(true);
    QVERIFY(controller.isStepValid(5));
}

void TestInstallerController::testDeviceDisappearanceOnRescanClearsSelections() {
    InstallerController controller(false);
    populateIdentityFields(controller);
    controller.loadStorageTopologyJsonForTest(sampleDualBootTopologyJson(true, false));

    QVERIFY(controller.selectInstallMode(QStringLiteral("existing_partition")));
    QVERIFY(controller.selectRootPartition(QStringLiteral("/dev/nvme0n1p5")));
    QCOMPARE(controller.selectedRootPartition(), QStringLiteral("/dev/nvme0n1p5"));
    QCOMPARE(controller.selectedEfiPartition(), QStringLiteral("/dev/nvme0n1p1"));
    QCOMPARE(controller.selectedDiskPath(), QStringLiteral("/dev/nvme0n1"));
    controller.setEraseConfirmation(QStringLiteral("INSTALL"));
    QVERIFY(controller.isStepValid(5));
    QVERIFY(controller.canStartInstall());

    // Rescan returns empty topology (target disk and partitions vanished).
    const QByteArray vanishedJson = QByteArrayLiteral(R"JSON({
        "firmware_mode": "UEFI",
        "live_medium_disk": "/dev/sda",
        "windows_detected": false,
        "windows_boot": null,
        "shrink_guidance": "",
        "disks": [],
        "efi_partitions": []
    })JSON");
    controller.loadStorageTopologyJsonForTest(vanishedJson);

    QVERIFY(controller.selectedRootPartition().isEmpty());
    QVERIFY(controller.selectedEfiPartition().isEmpty());
    QVERIFY(controller.selectedDiskPath().isEmpty());
    QVERIFY(controller.eraseConfirmation().isEmpty());
    QVERIFY(!controller.isStepValid(5));
    QVERIFY(!controller.canStartInstall());
}

void TestInstallerController::testCancelInstallAndReturnToReviewRecovery() {
    QTemporaryDir tempDir;
    QVERIFY(tempDir.isValid());

    const QString mockScriptPath = QDir(tempDir.path()).filePath(QStringLiteral("mock_cancellable.py"));
    {
        QFile script(mockScriptPath);
        QVERIFY(script.open(QIODevice::WriteOnly | QIODevice::Text));
        const QByteArray body = QByteArrayLiteral(R"PY(
import os
import signal
import sys
import time

cancel_file = None
for i, arg in enumerate(sys.argv[1:]):
    if arg == "--cancel-file" and i + 2 < len(sys.argv):
        cancel_file = sys.argv[i + 2]

# Simulate cross-UID pkexec boundary where SIGTERM from UID 1000 cannot reach UID 0:
# ignore SIGTERM and rely exclusively on the --cancel-file sentinel written by the UI.
signal.signal(signal.SIGTERM, signal.SIG_IGN)
_ = sys.stdin.readline()
print("15% Formatting target", flush=True)
for _ in range(100):
    if cancel_file and os.path.exists(cancel_file):
        print("Cleaning up target mounts", flush=True)
        sys.exit(143)
    time.sleep(0.05)
sys.exit(0)
)PY");
        QCOMPARE(script.write(body), static_cast<qint64>(body.size()));
        script.close();
    }

    InstallerController controller(false);
    populateValidController(controller);
    controller.setConfirmDir(tempDir.path());
    controller.setEraseConfirmation(QStringLiteral("ERASE"));
    controller.setBackendCommand(QStringLiteral("python3"), {mockScriptPath});

    QVERIFY(!controller.cancelRequested());
    QVERIFY(controller.startInstall());
    QCOMPARE(controller.installState(), QStringLiteral("running"));
    QTRY_COMPARE_WITH_TIMEOUT(controller.installPercent(), 15, 5000);

    controller.cancelInstall();
    QVERIFY(controller.cancelRequested());
    QVERIFY(controller.installLog().contains(QStringLiteral("Cancellation requested")));

    QTRY_COMPARE_WITH_TIMEOUT(controller.installState(), QStringLiteral("failed"), 5000);
    QVERIFY(controller.installError().contains(QStringLiteral("cancelled"), Qt::CaseInsensitive));
    QVERIFY(!QFileInfo::exists(controller.lastConfirmationTokenPath()));

    controller.returnToReview();
    QCOMPARE(controller.installState(), QStringLiteral("idle"));
    QCOMPARE(controller.currentStep(), 6);
    QVERIFY(!controller.cancelRequested());
    QVERIFY(controller.eraseConfirmation().isEmpty());
    QVERIFY(controller.installError().isEmpty());
    QCOMPARE(controller.installPercent(), 0);
}

void TestInstallerController::testLoopDeviceValidationAndPartitionMatching() {
    QVERIFY(SystemCatalog::isValidDiskPath(QStringLiteral("/dev/loop0")));
    QVERIFY(SystemCatalog::isValidDiskPath(QStringLiteral("/dev/loop12")));
    QVERIFY(!SystemCatalog::isValidDiskPath(QStringLiteral("/dev/loop0p1")));
    QVERIFY(!SystemCatalog::isValidDiskPath(QStringLiteral("/dev/loop")));
    QVERIFY(!SystemCatalog::isValidDiskPath(QStringLiteral("/dev/loopp1")));

    QVERIFY(SystemCatalog::isValidPartitionPath(QStringLiteral("/dev/loop0p1")));
    QVERIFY(SystemCatalog::isValidPartitionPath(QStringLiteral("/dev/loop12p3")));
    QVERIFY(!SystemCatalog::isValidPartitionPath(QStringLiteral("/dev/loop0")));
    QVERIFY(!SystemCatalog::isValidPartitionPath(QStringLiteral("/dev/loop0p")));

    QVERIFY(SystemCatalog::isDeviceOrPartitionOf(QStringLiteral("/dev/loop0"), QStringLiteral("/dev/loop0")));
    QVERIFY(SystemCatalog::isDeviceOrPartitionOf(QStringLiteral("/dev/loop0"), QStringLiteral("/dev/loop0p1")));
    QVERIFY(SystemCatalog::isDeviceOrPartitionOf(QStringLiteral("/dev/loop0"), QStringLiteral("/dev/loop0p12")));
    QVERIFY(!SystemCatalog::isDeviceOrPartitionOf(QStringLiteral("/dev/loop0"), QStringLiteral("/dev/loop01")));
    QVERIFY(!SystemCatalog::isDeviceOrPartitionOf(QStringLiteral("/dev/loop0"), QStringLiteral("/dev/loop1p1")));
    QVERIFY(!SystemCatalog::isDeviceOrPartitionOf(QStringLiteral("/dev/loop0p1"), QStringLiteral("/dev/loop0")));
    QVERIFY(!SystemCatalog::isDeviceOrPartitionOf(QStringLiteral("/dev/loop0"), QStringLiteral("/dev/loop0p")));
}

void TestInstallerController::testInstallTargetSummaryAndQmlModeAwareText() {
    InstallerController controller(false);
    populateIdentityFields(controller);
    controller.loadStorageTopologyJsonForTest(sampleDualBootTopologyJson(true, false));

    // Verify installTargetSummary across modes and unallocated swap review parity.
    QVERIFY(controller.selectInstallMode(QStringLiteral("existing_partition")));
    QVERIFY(controller.selectRootPartition(QStringLiteral("/dev/nvme0n1p5")));
    QCOMPARE(controller.installTargetSummary(), QStringLiteral("/dev/nvme0n1p5"));

    QVERIFY(controller.selectInstallMode(QStringLiteral("manual")));
    QCOMPARE(controller.installTargetSummary(), QStringLiteral("/dev/nvme0n1p5"));
    QVERIFY(controller.selectHomePartition(QStringLiteral("/dev/nvme0n1p6")));
    QCOMPARE(controller.installTargetSummary(), QStringLiteral("/dev/nvme0n1p5 (/), /dev/nvme0n1p6 (/home)"));

    QVERIFY(controller.selectInstallMode(QStringLiteral("unallocated")));
    QVERIFY(controller.selectFreeRegion(QStringLiteral("/dev/nvme0n1"), 209715200, 64424509440LL));
    QCOMPARE(controller.installTargetSummary(), QStringLiteral("unallocated space on /dev/nvme0n1"));
    controller.setIncludeSwap(true);
    {
        const QVariantList modSwap = controller.modifiedPartitions();
        QCOMPARE(modSwap.size(), qsizetype{1});
        QCOMPARE(modSwap.at(0).toMap().value(QStringLiteral("mountPoint")).toString(), QStringLiteral("/ + swap"));
        QVERIFY(modSwap.at(0).toMap().value(QStringLiteral("action")).toString().contains(
            QStringLiteral("swap"), Qt::CaseInsensitive));
    }
    controller.setIncludeSwap(false);
    {
        const QVariantList modNoSwap = controller.modifiedPartitions();
        QCOMPARE(modNoSwap.size(), qsizetype{1});
        QCOMPARE(modNoSwap.at(0).toMap().value(QStringLiteral("mountPoint")).toString(), QStringLiteral("/"));
        QVERIFY(!modNoSwap.at(0).toMap().value(QStringLiteral("action")).toString().contains(
            QStringLiteral("swap"), Qt::CaseInsensitive));
    }

    // Instantiate Main.qml and verify mode-aware text across Main, WelcomeStep, StorageStep, and InstallProgressStep.
    QQmlEngine engine;
    engine.rootContext()->setContextProperty(QStringLiteral("installerController"), &controller);
    QQmlComponent component(&engine);
    component.loadFromModule(QStringLiteral("MarkInstaller"), QStringLiteral("Main"));
    QVERIFY2(component.status() == QQmlComponent::Ready, qPrintable(component.errorString()));
    std::unique_ptr<QObject> rootObject(component.create());
    QVERIFY2(rootObject != nullptr, qPrintable(component.errorString()));

    auto collectTree = [](QObject *start) -> QList<QObject *> {
        QList<QObject *> visited;
        QSet<QObject *> seen;
        QList<QObject *> stack;
        if (start != nullptr) {
            stack.append(start);
        }
        while (!stack.isEmpty()) {
            QObject *cur = stack.takeLast();
            if (cur == nullptr || seen.contains(cur)) {
                continue;
            }
            seen.insert(cur);
            visited.append(cur);
            for (QObject *child : cur->children()) {
                if (!seen.contains(child)) {
                    stack.append(child);
                }
            }
            if (auto *item = qobject_cast<QQuickItem *>(cur)) {
                for (QQuickItem *visualChild : item->childItems()) {
                    if (!seen.contains(visualChild)) {
                        stack.append(visualChild);
                    }
                }
            }
            if (QObject *contentItem = cur->property("contentItem").value<QObject *>()) {
                if (!seen.contains(contentItem)) {
                    stack.append(contentItem);
                }
            }
        }
        return visited;
    };

    const QList<QObject *> allMainObjects = collectTree(rootObject.get());
    auto findNamedObject = [&allMainObjects](const QString &name) -> QObject * {
        for (QObject *obj : allMainObjects) {
            if (obj->objectName() == name) {
                return obj;
            }
        }
        return nullptr;
    };

    QObject *finalBtn = findNamedObject(QStringLiteral("finalInstallButton"));
    QObject *footerText = findNamedObject(QStringLiteral("sidebarFooterStatus"));
    QObject *welcomeStep = findNamedObject(QStringLiteral("welcomeStepItem"));
    QObject *progressWarning = findNamedObject(QStringLiteral("progressTargetWarning"));
    QObject *cancelBtn = findNamedObject(QStringLiteral("cancelInstallButton"));
    QObject *storageHeader = findNamedObject(QStringLiteral("storageStepHeader"));

    QVERIFY(finalBtn != nullptr);
    QVERIFY(footerText != nullptr);
    QVERIFY(welcomeStep != nullptr);
    QVERIFY(progressWarning != nullptr);
    QVERIFY(cancelBtn != nullptr);
    QVERIFY(storageHeader != nullptr);

    // WelcomeStep must have zero stale erase-only / "Not Offered in This Release" wording.
    QStringList welcomeStrings;
    const QList<QObject *> welcomeDescendants = collectTree(welcomeStep);
    for (QObject *obj : welcomeDescendants) {
        for (const char *prop : {"text", "title", "subtitle"}) {
            const QVariant val = obj->property(prop);
            if (val.isValid() && val.typeId() == QMetaType::QString) {
                const QString s = val.toString();
                if (!s.isEmpty()) {
                    welcomeStrings.append(s);
                }
            }
        }
    }
    const QString joinedWelcome = welcomeStrings.join(QLatin1Char('\n'));
    QVERIFY(!joinedWelcome.contains(QStringLiteral("Not Offered in This Release")));
    QVERIFY(!joinedWelcome.contains(QStringLiteral("Custom manual partitioning")));
    QVERIFY(!joinedWelcome.contains(QStringLiteral("Side-by-side dual boot")));
    QVERIFY(!joinedWelcome.contains(QStringLiteral("explicitly type ERASE")));
    QVERIFY(joinedWelcome.contains(QStringLiteral("Dedicated OS Partition")));
    QVERIFY(joinedWelcome.contains(QStringLiteral("GParted")));

    // Unallocated mode bindings
    QCoreApplication::processEvents();
    QCOMPARE(finalBtn->property("text").toString(), QStringLiteral("Install Mark Linux"));
    QCOMPARE(finalBtn->property("variant").toString(), QStringLiteral("primary"));
    QVERIFY(footerText->property("text").toString().contains(QStringLiteral("INSTALL")));
    QVERIFY(!footerText->property("text").toString().contains(QStringLiteral("ERASE")));
    QVERIFY(progressWarning->property("text").toString().contains(QStringLiteral("unallocated space on /dev/nvme0n1")));
    QCOMPARE(cancelBtn->property("text").toString(), QStringLiteral("Cancel Installation"));
    QCOMPARE(storageHeader->property("title").toString(), QStringLiteral("Select installation partition"));

    // Dedicated partition mode bindings
    QVERIFY(controller.selectInstallMode(QStringLiteral("existing_partition")));
    QVERIFY(controller.selectRootPartition(QStringLiteral("/dev/nvme0n1p5")));
    QCoreApplication::processEvents();
    QCOMPARE(finalBtn->property("text").toString(), QStringLiteral("Format Partition & Install"));
    QCOMPARE(finalBtn->property("variant").toString(), QStringLiteral("primary"));
    QVERIFY(progressWarning->property("text").toString().contains(QStringLiteral("/dev/nvme0n1p5")));

    // Manual mode bindings
    QVERIFY(controller.selectInstallMode(QStringLiteral("manual")));
    QCoreApplication::processEvents();
    QCOMPARE(finalBtn->property("text").toString(), QStringLiteral("Install Mark Linux"));
    QCOMPARE(finalBtn->property("variant").toString(), QStringLiteral("primary"));

    // Erase disk mode bindings
    QVERIFY(controller.selectInstallMode(QStringLiteral("erase_disk")));
    QCoreApplication::processEvents();
    QCOMPARE(finalBtn->property("text").toString(), QStringLiteral("Erase Disk & Install"));
    QCOMPARE(finalBtn->property("variant").toString(), QStringLiteral("danger"));
    QVERIFY(footerText->property("text").toString().contains(QStringLiteral("ERASE")));
    QCOMPARE(storageHeader->property("title").toString(), QStringLiteral("Select target disk to erase"));

    QVERIFY(controller.selectDisk(QStringLiteral("/dev/nvme0n1")));
    QCOMPARE(controller.installTargetSummary(), QStringLiteral("/dev/nvme0n1"));

    rootObject.reset();
    QCoreApplication::processEvents();
}

QTEST_MAIN(TestInstallerController)
#include "tst_installer_controller.moc"
