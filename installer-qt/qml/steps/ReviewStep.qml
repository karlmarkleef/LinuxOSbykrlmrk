import QtQuick
import QtQuick.Layouts
import QtQuick.Controls

ColumnLayout {
    id: reviewStep
    spacing: Theme.space4

    readonly property bool isFullDiskErase: installerController.installMode === "erase_disk"
    readonly property bool isUnallocatedMode:
        installerController.installMode === "unallocated" ||
        installerController.installMode === "alongside"

    readonly property string installModelDisplay: {
        switch (installerController.installMode) {
        case "existing_partition":
            return "Dedicated OS Partition (Mode A)"
        case "manual":
            return "Manual Partition Layout (Mode B)"
        case "unallocated":
        case "alongside":
            return "Unallocated Space (Mode C)"
        default:
            return "Erase Entire Disk (Whole-Disk GPT)"
        }
    }

    readonly property string targetPartitionDisplay: {
        if (isFullDiskErase) {
            return "Whole disk (" + (installerController.selectedDiskPath || "not selected") + ")"
        }
        if (isUnallocatedMode) {
            return "New partition in unallocated space on " + (installerController.selectedDiskPath || "not selected")
        }
        return installerController.selectedRootPartition.length > 0
                   ? installerController.selectedRootPartition
                   : "Not selected"
    }

    readonly property string existingFilesystemDisplay: {
        if (isFullDiskErase) {
            return "Existing partition table (will be wiped)"
        }
        if (isUnallocatedMode) {
            return "Unallocated space"
        }
        var info = installerController.selectedRootPartitionInfo
        return (info && info.fstype && info.fstype.length > 0) ? info.fstype : "unformatted"
    }

    readonly property string mountPointSummary: {
        if (isFullDiskErase) {
            return "/ (root) + /boot (512 MiB FAT32)"
        }
        var mounts = ["/ (root)"]
        if (installerController.installMode === "manual" && installerController.selectedHomePartition.length > 0) {
            mounts.push("/home \u2192 " + installerController.selectedHomePartition +
                        (installerController.formatHome ? " (WILL BE FORMATTED)" : " (Preserved)"))
        }
        return mounts.join("  \u2022  ")
    }

    StepHeader {
        Layout.fillWidth: true
        kicker: "Step 7 of 7"
        title: "Review & Confirm Installation"
        subtitle: reviewStep.isFullDiskErase
                      ? "Verify every setting carefully before erasing the target disk and installing Mark Linux."
                      : "Verify your target partition, EFI boot destination, and the exact list of modified vs untouched partitions."
    }

    ValidationBanner {
        Layout.fillWidth: true
        title: "Configuration Incomplete"
        text: installerController.overallValidationError
        variant: "danger"
    }

    // Complete Installation Summary Card
    LeosCard {
        Layout.fillWidth: true
        title: "Installation Summary"
        subtitle: "These exact settings will be passed to the privileged Mark Linux installer backend."

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0

            Repeater {
                model: [
                    {
                        label: "Installation Model",
                        value: reviewStep.installModelDisplay,
                        mono: false
                    },
                    {
                        label: "Target Physical Disk",
                        value: installerController.selectedDiskPath.length > 0
                                   ? (installerController.selectedDiskPath + " \u2022 " +
                                      installerController.selectedDiskSizeDisplay + " \u2022 " +
                                      installerController.selectedDiskModel)
                                   : "Not selected",
                        mono: true
                    },
                    {
                        label: "Target Partition",
                        value: reviewStep.targetPartitionDisplay,
                        mono: true
                    },
                    {
                        label: "Existing Filesystem",
                        value: reviewStep.existingFilesystemDisplay,
                        mono: true
                    },
                    {
                        label: "Proposed Filesystem",
                        value: installerController.filesystem +
                               ((reviewStep.isFullDiskErase || reviewStep.isUnallocatedMode)
                                    ? (installerController.includeSwap ? " + RAM-adaptive swap partition" : " (no swap partition)")
                                    : ""),
                        mono: true
                    },
                    {
                        label: "Mount Point",
                        value: reviewStep.mountPointSummary,
                        mono: true
                    },
                    {
                        label: "EFI System Partition (/boot/efi)",
                        value: reviewStep.isFullDiskErase
                                   ? "New 512 MiB FAT32 /boot partition"
                                   : ((installerController.selectedEfiPartition.length > 0
                                           ? installerController.selectedEfiPartition
                                           : "Not selected") + " (Preserved \u2014 NOT formatted)"),
                        mono: true
                    },
                    {
                        label: "Bootloader Destination",
                        value: installerController.bootloaderSummary,
                        mono: false
                    },
                    {
                        label: "Performance Profile",
                        value: installerController.performanceProfile,
                        mono: false
                    },
                    {
                        label: "Language / Locale",
                        value: installerController.locale,
                        mono: true
                    },
                    {
                        label: "Region / Format Locale",
                        value: installerController.region,
                        mono: true
                    },
                    {
                        label: "Date & Time Format",
                        value: installerController.dateFormatLabel + " (" + installerController.dateFormat + ")",
                        mono: false
                    },
                    {
                        label: "Timezone",
                        value: installerController.timezone + " (" + installerController.timezoneOffset + ")",
                        mono: true
                    },
                    {
                        label: "Keyboard Layout",
                        value: installerController.keyboardLayoutLabel +
                               (installerController.keyboardVariant.length > 0
                                    ? (" \u2022 variant: " + installerController.keyboardVariant)
                                    : " \u2022 variant: default"),
                        mono: false
                    },
                    {
                        label: "Hostname",
                        value: installerController.hostname,
                        mono: true
                    },
                    {
                        label: "Account",
                        value: installerController.fullName + " (@" + installerController.username + ")",
                        mono: false
                    }
                ]

                delegate: ColumnLayout {
                    required property var modelData
                    required property int index

                    Layout.fillWidth: true
                    spacing: 0

                    Rectangle {
                        visible: index > 0
                        Layout.fillWidth: true
                        Layout.preferredHeight: 1
                        color: Theme.border
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        Layout.topMargin: 10
                        Layout.bottomMargin: 10
                        spacing: 16

                        Text {
                            Layout.preferredWidth: 210
                            text: modelData.label
                            color: Theme.textMuted
                            font.family: Theme.fontFamily
                            font.pixelSize: Theme.fontSmall
                            font.weight: Font.DemiBold
                        }

                        Text {
                            Layout.fillWidth: true
                            text: modelData.value
                            color: Theme.text
                            font.family: modelData.mono ? Theme.monoFontFamily : Theme.fontFamily
                            font.pixelSize: Theme.fontBody
                            font.weight: Font.Medium
                            wrapMode: Text.WordWrap
                        }
                    }
                }
            }
        }
    }

    // Exact Partitions to be Modified vs Remaining Untouched
    LeosCard {
        Layout.fillWidth: true
        title: "Partition Modification Plan"
        subtitle: "Exact accounting of partitions that will be modified/formatted versus every partition across all disks that will remain untouched."

        // 1. Exact Partitions to be Modified
        Text {
            text: "Partitions to be Modified (" + installerController.modifiedPartitions.length + ")"
            color: Theme.danger
            font.family: Theme.fontFamily
            font.pixelSize: Theme.fontBody
            font.weight: Font.Bold
        }

        Text {
            visible: installerController.modifiedPartitions.length === 0
            Layout.fillWidth: true
            text: "No target partition selected yet."
            color: Theme.textMuted
            font.family: Theme.fontFamily
            font.pixelSize: Theme.fontSmall
        }

        ColumnLayout {
            visible: installerController.modifiedPartitions.length > 0
            Layout.fillWidth: true
            spacing: 8

            Repeater {
                model: installerController.modifiedPartitions

                delegate: Rectangle {
                    required property var modelData
                    required property int index

                    Layout.fillWidth: true
                    radius: Theme.radiusInput
                    color: Theme.dangerBg
                    border.width: 1
                    border.color: Theme.dangerBorder
                    implicitHeight: modRow.implicitHeight + 20

                    RowLayout {
                        id: modRow
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.leftMargin: 12
                        anchors.rightMargin: 12
                        spacing: 10

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2

                            Flow {
                                Layout.fillWidth: true
                                spacing: 8

                                Text {
                                    text: modelData.path
                                    color: Theme.text
                                    font.family: Theme.monoFontFamily
                                    font.pixelSize: Theme.fontBody
                                    font.weight: Font.Bold
                                }

                                LeosBadge {
                                    text: modelData.action
                                    variant: "danger"
                                }
                            }

                            Text {
                                Layout.fillWidth: true
                                text: "Disk: " + modelData.parentDisk +
                                      "  \u2022  Existing FS: " + (modelData.fstype && modelData.fstype.length > 0 ? modelData.fstype : "unformatted") +
                                      "  \u2022  Mount: " + modelData.mountPoint
                                color: Theme.textMuted
                                font.family: Theme.monoFontFamily
                                font.pixelSize: Theme.fontCaption
                                wrapMode: Text.WordWrap
                            }
                        }

                        LeosBadge {
                            text: modelData.sizeDisplay
                            variant: "danger"
                            monospace: true
                        }
                    }
                }
            }
        }

        // 2. Exact Partitions Remaining Untouched
        Text {
            Layout.topMargin: 8
            text: "Partitions Remaining Untouched (" + installerController.untouchedPartitions.length + ")"
            color: Theme.success
            font.family: Theme.fontFamily
            font.pixelSize: Theme.fontBody
            font.weight: Font.Bold
        }

        Text {
            visible: installerController.untouchedPartitions.length === 0
            Layout.fillWidth: true
            text: reviewStep.isFullDiskErase
                      ? "No untouched partitions on other disks detected."
                      : "No other existing partitions detected."
            color: Theme.textMuted
            font.family: Theme.fontFamily
            font.pixelSize: Theme.fontSmall
        }

        ColumnLayout {
            visible: installerController.untouchedPartitions.length > 0
            Layout.fillWidth: true
            spacing: 8

            Repeater {
                model: installerController.untouchedPartitions

                delegate: Rectangle {
                    required property var modelData
                    required property int index

                    Layout.fillWidth: true
                    radius: Theme.radiusInput
                    color: Theme.surfaceAlt
                    border.width: 1
                    border.color: Theme.successBorder
                    implicitHeight: untouchedRow.implicitHeight + 18

                    RowLayout {
                        id: untouchedRow
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.leftMargin: 12
                        anchors.rightMargin: 12
                        spacing: 10

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2

                            Flow {
                                Layout.fillWidth: true
                                spacing: 8

                                Text {
                                    text: modelData.path
                                    color: Theme.text
                                    font.family: Theme.monoFontFamily
                                    font.pixelSize: Theme.fontSmall
                                    font.weight: Font.Bold
                                }

                                LeosBadge {
                                    text: modelData.action
                                    variant: modelData.osRole === "efi" ? "teal" : "success"
                                }
                            }

                            Text {
                                Layout.fillWidth: true
                                text: "Disk: " + modelData.parentDisk +
                                      "  \u2022  FS: " + (modelData.fstype && modelData.fstype.length > 0 ? modelData.fstype : "unformatted") +
                                      (modelData.existingOsHint && modelData.existingOsHint.length > 0
                                           ? ("  \u2022  " + modelData.existingOsHint)
                                           : (modelData.label && modelData.label.length > 0 ? ("  \u2022  " + modelData.label) : ""))
                                color: Theme.textMuted
                                font.family: Theme.monoFontFamily
                                font.pixelSize: Theme.fontCaption
                                wrapMode: Text.WordWrap
                            }
                        }

                        LeosBadge {
                            text: modelData.sizeDisplay
                            variant: "muted"
                            monospace: true
                        }
                    }
                }
            }
        }
    }

    // Partition-Scoped / Full-Disk Erase Confirmation Gate
    Rectangle {
        Layout.fillWidth: true
        radius: Theme.radiusCard
        color: reviewStep.isFullDiskErase ? Theme.dangerBg : Theme.warningBg
        border.width: 1
        border.color: reviewStep.isFullDiskErase ? Theme.dangerBorder : Theme.warningBorder
        implicitHeight: dangerCol.implicitHeight + 40

        ColumnLayout {
            id: dangerCol
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            anchors.margins: 20
            spacing: 12

            RowLayout {
                Layout.fillWidth: true
                spacing: 10

                LeosBadge {
                    text: reviewStep.isFullDiskErase
                              ? "FULL-DISK ERASE CONFIRMATION"
                              : "PARTITION INSTALLATION CONFIRMATION"
                    variant: reviewStep.isFullDiskErase ? "danger" : "warning"
                }

                Text {
                    Layout.fillWidth: true
                    text: reviewStep.isFullDiskErase
                              ? "Full-Disk Erase Confirmation Required"
                              : "Partition Installation Confirmation Required"
                    color: reviewStep.isFullDiskErase ? Theme.danger : Theme.warning
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontH3
                    font.weight: Font.Bold
                    wrapMode: Text.WordWrap
                }
            }

            Text {
                Layout.fillWidth: true
                text: installerController.destructiveSummaryText
                color: Theme.text
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontSmall
                wrapMode: Text.WordWrap
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 6

                Text {
                    text: "Type " + installerController.expectedConfirmationWord + " to enable installation"
                    color: Theme.text
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontSmall
                    font.weight: Font.Bold
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 12

                    LeosTextField {
                        id: eraseConfirmField
                        Layout.fillWidth: true
                        monospace: true
                        placeholderText: installerController.expectedConfirmationWord
                        text: installerController.eraseConfirmation
                        invalid: text.length > 0 && !installerController.eraseConfirmed
                        onTextEdited: {
                            if (installerController.eraseConfirmation !== text) {
                                installerController.eraseConfirmation = text
                            }
                        }
                    }

                    LeosBadge {
                        text: installerController.eraseConfirmed ? "Confirmed" : "Locked"
                        variant: installerController.eraseConfirmed ? "success" : "danger"
                    }
                }
            }
        }
    }
}
