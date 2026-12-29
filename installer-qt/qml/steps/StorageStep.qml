import QtQuick
import QtQuick.Layouts
import QtQuick.Controls

ColumnLayout {
    id: storageStep
    spacing: Theme.space4

    readonly property bool isPartitionMode: installerController.installMode !== "erase_disk"
    readonly property bool isUnallocatedMode:
        installerController.installMode === "unallocated" ||
        installerController.installMode === "alongside"
    readonly property bool isManualMode: installerController.installMode === "manual"
    readonly property bool isDedicatedMode: installerController.installMode === "existing_partition"
    readonly property bool showSwapOption:
        installerController.installMode === "erase_disk" || storageStep.isUnallocatedMode

    readonly property bool hasUsableFreeRegion: {
        var regions = installerController.availableFreeRegions
        for (var i = 0; i < regions.length; ++i) {
            if (regions[i].usableForInstall) {
                return true
            }
        }
        return false
    }

    function roleDisplayLabel(part) {
        if (part.existingOsHint && part.existingOsHint.length > 0) {
            return part.existingOsHint
        }
        switch (part.osRole) {
        case "efi":
            return "EFI System Partition"
        case "msr":
            return "Microsoft Reserved (MSR)"
        case "windows_recovery":
            return "Windows Recovery"
        case "windows":
            return "Windows System / OS"
        case "data":
            return "Data Partition"
        case "linux":
            return "Linux Partition"
        case "swap":
            return "Linux Swap"
        case "unformatted":
            return "Unformatted Partition"
        default:
            return part.osRole && part.osRole.length > 0 ? part.osRole : "Partition"
        }
    }

    function isSystemOsRole(role) {
        return role === "windows" || role === "msr" || role === "windows_recovery"
    }

    StepHeader {
        objectName: "storageStepHeader"
        Layout.fillWidth: true
        kicker: "Step 6 of 7"
        title: installerController.installMode === "erase_disk"
                   ? "Select target disk to erase"
                   : "Select installation partition"
        subtitle: installerController.installMode === "erase_disk"
                      ? "Choose a whole physical disk (>= 20 GiB) to wipe and repartition with a fresh GPT layout for Mark Linux."
                      : "Choose a dedicated partition for Mark Linux, configure mount points manually, or use unallocated space. Existing OS and data partitions remain untouched."
    }

    ValidationBanner {
        Layout.fillWidth: true
        title: "Disk Scan Notice"
        text: installerController.diskScanError
        variant: "warning"
    }

    ValidationBanner {
        Layout.fillWidth: true
        title: "Storage Selection Required"
        text: installerController.storageValidationError
        variant: "danger"
    }

    // Compact 4-Tab Installation Mode Bar
    LeosCard {
        Layout.fillWidth: true

        RowLayout {
            Layout.fillWidth: true
            spacing: 12

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2

                Text {
                    text: "Installation Model"
                    color: Theme.text
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontH3
                    font.weight: Font.Bold
                }

                Text {
                    Layout.fillWidth: true
                    text: "Mark Linux installs onto a dedicated OS partition by default so existing OS and data partitions remain separated and untouched."
                    color: Theme.textMuted
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontSmall
                    wrapMode: Text.WordWrap
                }
            }

            LeosButton {
                text: installerController.scanningDisks ? "Scanning..." : "Rescan disks"
                variant: "secondary"
                compact: true
                enabled: !installerController.scanningDisks
                onClicked: installerController.scanDisks()
            }
        }

        GridLayout {
            Layout.fillWidth: true
            columns: 4
            columnSpacing: 8
            rowSpacing: 8

            Repeater {
                model: [
                    {
                        id: "existing_partition",
                        title: "Dedicated Partition",
                        badge: "Primary",
                        desc: "Install into one existing partition (/)."
                    },
                    {
                        id: "manual",
                        title: "Manual Layout",
                        badge: "Custom",
                        desc: "Assign /, /boot/efi, and optional /home."
                    },
                    {
                        id: "unallocated",
                        title: "Unallocated Space",
                        badge: "Free Space",
                        desc: "Create new partition(s) in free GPT space."
                    },
                    {
                        id: "erase_disk",
                        title: "Erase Entire Disk",
                        badge: "Full Disk",
                        desc: "Wipe a whole disk and create fresh GPT."
                    }
                ]

                delegate: AbstractButton {
                    id: modeTab
                    required property var modelData
                    required property int index

                    readonly property bool selected:
                        installerController.installMode === modelData.id ||
                        (modelData.id === "unallocated" && installerController.installMode === "alongside")

                    Layout.fillWidth: true
                    padding: 10
                    implicitHeight: modeCol.implicitHeight + 20
                    hoverEnabled: true
                    activeFocusOnTab: true
                    onClicked: installerController.selectInstallMode(modelData.id)

                    background: Rectangle {
                        radius: Theme.radiusBanner
                        color: modeTab.selected
                                   ? Theme.accentBg
                                   : (modeTab.hovered ? Theme.surfaceHigh : Theme.surfaceAlt)
                        border.width: modeTab.activeFocus ? 2 : (modeTab.selected ? 2 : 1)
                        border.color: modeTab.activeFocus || modeTab.selected
                                          ? Theme.accent
                                          : Theme.border
                    }

                    contentItem: ColumnLayout {
                        id: modeCol
                        spacing: 4

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 6

                            Text {
                                Layout.fillWidth: true
                                text: modelData.title
                                color: Theme.text
                                font.family: Theme.fontFamily
                                font.pixelSize: Theme.fontSmall
                                font.weight: Font.Bold
                                wrapMode: Text.WordWrap
                            }

                            LeosBadge {
                                text: modelData.badge
                                variant: modeTab.selected
                                             ? "accent"
                                             : (modelData.id === "erase_disk" ? "warning" : "teal")
                            }
                        }

                        Text {
                            Layout.fillWidth: true
                            text: modelData.desc
                            color: Theme.textMuted
                            font.family: Theme.fontFamily
                            font.pixelSize: Theme.fontCaption
                            wrapMode: Text.WordWrap
                        }
                    }
                }
            }
        }
    }

    // Hierarchical Physical Disk -> Child Partitions Cards (Dedicated, Manual, Unallocated modes)
    LeosCard {
        visible: storageStep.isPartitionMode
        Layout.fillWidth: true
        title: storageStep.isUnallocatedMode
                   ? "Physical Disks & Unallocated Regions"
                   : (storageStep.isManualMode
                          ? "Physical Disks & Manual Partition Assignment"
                          : "Physical Disks & Partitions")
        subtitle: storageStep.isUnallocatedMode
                      ? "Select an unallocated GPT region (>= 20 GiB). Existing OS and data partitions are never shrunk or modified."
                      : (storageStep.isManualMode
                             ? "Assign a dedicated root (/) partition (will be formatted) and optionally assign a separate /home partition."
                             : "Select one eligible partition (>= 20 GiB) for Mark Linux root (/). Protected OS, EFI, and mounted partitions are locked.")

        // OS-neutral unallocated guidance when no usable free region exists in Unallocated Space mode
        Rectangle {
            visible: storageStep.isUnallocatedMode && !storageStep.hasUsableFreeRegion
            Layout.fillWidth: true
            radius: Theme.radiusBanner
            color: Theme.warningBg
            border.width: 1
            border.color: Theme.warningBorder
            implicitHeight: shrinkCol.implicitHeight + 28

            ColumnLayout {
                id: shrinkCol
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                anchors.margins: 14
                spacing: 6

                Text {
                    Layout.fillWidth: true
                    text: "No Usable Unallocated Space (>= 20 GiB) Found"
                    color: Theme.warning
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontBody
                    font.weight: Font.Bold
                    wrapMode: Text.WordWrap
                }

                Text {
                    Layout.fillWidth: true
                    text: installerController.shrinkGuidance.length > 0
                              ? installerController.shrinkGuidance
                              : "Mark Linux does not automatically shrink existing partitions. Prepare at least 20 GiB of unallocated GPT space using a partition manager (such as GParted or your existing OS disk manager), or switch to Dedicated Partition mode."
                    color: Theme.text
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontSmall
                    wrapMode: Text.WordWrap
                }
            }
        }

        // Empty state when no disks discovered
        Text {
            visible: installerController.topologyDisks.length === 0
            Layout.fillWidth: true
            text: "No writable physical disks detected. Click Rescan disks or switch to Erase Entire Disk."
            color: Theme.textMuted
            font.family: Theme.fontFamily
            font.pixelSize: Theme.fontSmall
            wrapMode: Text.WordWrap
        }

        // Hierarchical Disk Cards
        ColumnLayout {
            visible: installerController.topologyDisks.length > 0
            Layout.fillWidth: true
            spacing: 12

            Repeater {
                model: installerController.topologyDisks

                delegate: Rectangle {
                    id: diskGroup
                    required property var modelData
                    required property int index

                    Layout.fillWidth: true
                    radius: Theme.radiusBanner
                    color: Theme.surfaceAlt
                    border.width: 1
                    border.color: Theme.border
                    implicitHeight: diskGroupCol.implicitHeight + 28

                    ColumnLayout {
                        id: diskGroupCol
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.top: parent.top
                        anchors.margins: 14
                        spacing: 10

                        // Disk Header Row
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 10

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2

                                RowLayout {
                                    spacing: 8

                                    Text {
                                        text: diskGroup.modelData.path
                                        color: Theme.text
                                        font.family: Theme.monoFontFamily
                                        font.pixelSize: Theme.fontH3
                                        font.weight: Font.Bold
                                    }

                                    LeosBadge {
                                        text: diskGroup.modelData.pttype.length > 0
                                                  ? diskGroup.modelData.pttype.toUpperCase()
                                                  : "NO TABLE"
                                        variant: diskGroup.modelData.isGpt ? "teal" : "warning"
                                        monospace: true
                                    }

                                    LeosBadge {
                                        visible: !diskGroup.modelData.isGpt
                                        text: "GPT Required for Partition Modes"
                                        variant: "warning"
                                    }
                                }

                                Text {
                                    Layout.fillWidth: true
                                    text: diskGroup.modelData.model +
                                          "  \u2022  " + diskGroup.modelData.partitions.length + " partition(s)"
                                    color: Theme.textMuted
                                    font.family: Theme.fontFamily
                                    font.pixelSize: Theme.fontSmall
                                    elide: Text.ElideRight
                                }
                            }

                            LeosBadge {
                                text: diskGroup.modelData.sizeDisplay
                                variant: "accent"
                                monospace: true
                            }
                        }

                        // Indented Child Partitions Container
                        ColumnLayout {
                            Layout.fillWidth: true
                            Layout.leftMargin: 16
                            spacing: 8

                            Text {
                                visible: diskGroup.modelData.partitions.length === 0
                                Layout.fillWidth: true
                                text: "No existing partitions on this disk."
                                color: Theme.textMuted
                                font.family: Theme.fontFamily
                                font.pixelSize: Theme.fontCaption
                            }

                            Repeater {
                                model: diskGroup.modelData.partitions

                                delegate: Rectangle {
                                    id: partRowCard
                                    required property var modelData
                                    required property int index

                                    readonly property bool isRootSelected:
                                        !storageStep.isUnallocatedMode &&
                                        installerController.selectedRootPartition === modelData.path
                                    readonly property bool isHomeSelected:
                                        storageStep.isManualMode &&
                                        installerController.selectedHomePartition === modelData.path
                                    readonly property bool isEfi: modelData.osRole === "efi"
                                    readonly property bool isSystemOs: storageStep.isSystemOsRole(modelData.osRole)
                                    readonly property bool canClickRoot:
                                        diskGroup.modelData.isGpt &&
                                        !storageStep.isUnallocatedMode &&
                                        modelData.eligibleForRoot
                                    readonly property bool canClickCardBodyForRoot:
                                        canClickRoot && !(storageStep.isManualMode && isHomeSelected)
                                    readonly property bool canUseAsHome:
                                        diskGroup.modelData.isGpt &&
                                        storageStep.isManualMode &&
                                        modelData.eligibleForHome &&
                                        modelData.path !== installerController.selectedRootPartition &&
                                        modelData.path !== installerController.selectedEfiPartition

                                    Layout.fillWidth: true
                                    radius: Theme.radiusInput
                                    color: partRowCard.isRootSelected
                                               ? Theme.dangerBg
                                               : (partRowCard.isHomeSelected
                                                      ? Theme.accentBg
                                                      : (partMouse.containsMouse && partRowCard.canClickCardBodyForRoot
                                                             ? Theme.surfaceHigh
                                                             : Theme.surface))
                                    border.width: (partRowCard.isRootSelected || partRowCard.isHomeSelected) ? 2 : 1
                                    border.color: partRowCard.isRootSelected
                                                      ? Theme.danger
                                                      : (partRowCard.isHomeSelected ? Theme.accent : Theme.border)
                                    opacity: (storageStep.isUnallocatedMode || partRowCard.canClickRoot || partRowCard.canUseAsHome || partRowCard.isEfi)
                                                 ? 1.0
                                                 : 0.72
                                    implicitHeight: partInnerRow.implicitHeight + 20

                                    MouseArea {
                                        id: partMouse
                                        anchors.fill: parent
                                        hoverEnabled: true
                                        enabled: partRowCard.canClickCardBodyForRoot
                                        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                                        onClicked: installerController.selectRootPartition(partRowCard.modelData.path)
                                    }

                                    RowLayout {
                                        id: partInnerRow
                                        anchors.left: parent.left
                                        anchors.right: parent.right
                                        anchors.verticalCenter: parent.verticalCenter
                                        anchors.leftMargin: 12
                                        anchors.rightMargin: 12
                                        spacing: 10

                                        ColumnLayout {
                                            Layout.fillWidth: true
                                            spacing: 4

                                            Flow {
                                                Layout.fillWidth: true
                                                spacing: 6

                                                Text {
                                                    text: "#" + partRowCard.modelData.partNumber + "  " + partRowCard.modelData.path
                                                    color: Theme.text
                                                    font.family: Theme.monoFontFamily
                                                    font.pixelSize: Theme.fontBody
                                                    font.weight: Font.Bold
                                                }

                                                LeosBadge {
                                                    visible: partRowCard.isRootSelected
                                                    text: "Selected for / (WILL BE FORMATTED)"
                                                    variant: "danger"
                                                }

                                                LeosBadge {
                                                    visible: partRowCard.isHomeSelected
                                                    text: installerController.formatHome
                                                              ? "Selected for /home (FORMAT)"
                                                              : "Selected for /home (Preserved)"
                                                    variant: installerController.formatHome ? "danger" : "success"
                                                }

                                                LeosBadge {
                                                    visible: partRowCard.isEfi
                                                    text: "EFI \u2014 Preserved"
                                                    variant: "teal"
                                                }

                                                LeosBadge {
                                                    visible: !partRowCard.isEfi && partRowCard.modelData.isProtected
                                                    text: partRowCard.isSystemOs
                                                              ? "Protected: System/OS"
                                                              : "Protected"
                                                    variant: "warning"
                                                }

                                                LeosBadge {
                                                    visible: !partRowCard.isEfi &&
                                                             !partRowCard.modelData.isProtected &&
                                                             partRowCard.modelData.containsExistingData &&
                                                             !partRowCard.isRootSelected &&
                                                             !partRowCard.isHomeSelected
                                                    text: "Existing Data \u2014 Untouched"
                                                    variant: "teal"
                                                }

                                                LeosBadge {
                                                    visible: partRowCard.modelData.isMounted
                                                    text: "Mounted"
                                                    variant: "warning"
                                                }
                                            }

                                            Text {
                                                Layout.fillWidth: true
                                                text: {
                                                    var p = partRowCard.modelData
                                                    var bits = []
                                                    bits.push("FS: " + (p.fstype.length > 0 ? p.fstype : "unformatted"))
                                                    bits.push("Role: " + storageStep.roleDisplayLabel(p))
                                                    if (p.label.length > 0) {
                                                        bits.push("Label: " + p.label)
                                                    }
                                                    if (p.fsUsedDisplay.length > 0 || p.fsAvailDisplay.length > 0) {
                                                        var usage = []
                                                        if (p.fsUsedDisplay.length > 0) {
                                                            usage.push("Used " + p.fsUsedDisplay)
                                                        }
                                                        if (p.fsAvailDisplay.length > 0) {
                                                            usage.push("Free " + p.fsAvailDisplay)
                                                        }
                                                        bits.push(usage.join(" / "))
                                                    }
                                                    if (p.mountpointsDisplay.length > 0) {
                                                        bits.push("Mounted: " + p.mountpointsDisplay)
                                                    }
                                                    if (!p.eligibleForRoot && !storageStep.isUnallocatedMode) {
                                                        if (p.protectionReason.length > 0) {
                                                            bits.push(p.protectionReason)
                                                        } else if (!p.isMounted && p.osRole !== "efi" && p.sizeBytes < 21474836480) {
                                                            bits.push("Smaller than 20 GiB minimum for /")
                                                        }
                                                    }
                                                    return bits.join("  \u2022  ")
                                                }
                                                color: Theme.textMuted
                                                font.family: Theme.fontFamily
                                                font.pixelSize: Theme.fontCaption
                                                wrapMode: Text.WordWrap
                                            }
                                        }

                                        // Manual mode inline assignment buttons
                                        RowLayout {
                                            visible: storageStep.isManualMode && (partRowCard.canClickRoot || partRowCard.canUseAsHome || partRowCard.isHomeSelected)
                                            spacing: 6

                                            LeosButton {
                                                visible: partRowCard.canClickRoot
                                                text: partRowCard.isRootSelected ? "/" : "Set /"
                                                variant: partRowCard.isRootSelected ? "danger" : "secondary"
                                                compact: true
                                                onClicked: installerController.selectRootPartition(partRowCard.modelData.path)
                                            }

                                            LeosButton {
                                                visible: partRowCard.canUseAsHome || partRowCard.isHomeSelected
                                                text: partRowCard.isHomeSelected ? "Clear /home" : "Set /home"
                                                variant: partRowCard.isHomeSelected ? "primary" : "secondary"
                                                compact: true
                                                onClicked: installerController.selectHomePartition(
                                                               partRowCard.isHomeSelected ? "" : partRowCard.modelData.path)
                                            }
                                        }

                                        LeosBadge {
                                            text: partRowCard.modelData.sizeDisplay
                                            variant: partRowCard.isRootSelected ? "danger" : "muted"
                                            monospace: true
                                        }
                                    }
                                }
                            }

                            // Nested Unallocated Free Regions (shown in Unallocated Space mode)
                            Repeater {
                                model: storageStep.isUnallocatedMode ? diskGroup.modelData.freeRegions : []

                                delegate: AbstractButton {
                                    id: freeRegionCard
                                    required property var modelData
                                    required property int index

                                    readonly property bool selected:
                                        installerController.selectedDiskPath === modelData.diskPath &&
                                        installerController.selectedFreeStartSector === modelData.startSector &&
                                        installerController.selectedFreeSizeBytes === modelData.sizeBytes

                                    Layout.fillWidth: true
                                    enabled: diskGroup.modelData.isGpt && modelData.usableForInstall
                                    opacity: enabled ? 1.0 : 0.55
                                    leftPadding: 12
                                    rightPadding: 12
                                    topPadding: 10
                                    bottomPadding: 10
                                    implicitHeight: freeRegionRow.implicitHeight + 20
                                    hoverEnabled: true
                                    activeFocusOnTab: enabled
                                    onClicked: installerController.selectFreeRegion(
                                                   modelData.diskPath,
                                                   modelData.startSector,
                                                   modelData.sizeBytes)

                                    background: Rectangle {
                                        radius: Theme.radiusInput
                                        color: freeRegionCard.selected
                                                   ? Theme.accentBg
                                                   : (freeRegionCard.hovered && freeRegionCard.enabled
                                                          ? Theme.surfaceHigh
                                                          : Theme.surface)
                                        border.width: freeRegionCard.selected ? 2 : 1
                                        border.color: freeRegionCard.selected ? Theme.accent : Theme.tealBorder
                                    }

                                    contentItem: RowLayout {
                                        id: freeRegionRow
                                        spacing: 10

                                        ColumnLayout {
                                            Layout.fillWidth: true
                                            spacing: 2

                                            RowLayout {
                                                spacing: 8

                                                Text {
                                                    text: "Unallocated Free Space"
                                                    color: Theme.text
                                                    font.family: Theme.fontFamily
                                                    font.pixelSize: Theme.fontBody
                                                    font.weight: Font.Bold
                                                }

                                                LeosBadge {
                                                    visible: freeRegionCard.selected
                                                    text: "Selected Target"
                                                    variant: "accent"
                                                }

                                                LeosBadge {
                                                    visible: !modelData.usableForInstall
                                                    text: "Too Small (< 20 GiB)"
                                                    variant: "warning"
                                                }
                                            }

                                            Text {
                                                Layout.fillWidth: true
                                                text: modelData.diskPath + "  \u2022  Start sector " + modelData.startSector
                                                color: Theme.textMuted
                                                font.family: Theme.monoFontFamily
                                                font.pixelSize: Theme.fontCaption
                                            }
                                        }

                                        LeosBadge {
                                            text: modelData.sizeDisplay
                                            variant: freeRegionCard.selected ? "accent" : "teal"
                                            monospace: true
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Format /home toggle in Manual mode (default OFF for safety)
        Rectangle {
            visible: storageStep.isManualMode && installerController.selectedHomePartition.length > 0
            Layout.fillWidth: true
            radius: Theme.radiusBanner
            color: Theme.surfaceAlt
            border.width: 1
            border.color: installerController.formatHome ? Theme.dangerBorder : Theme.border
            implicitHeight: formatHomeRow.implicitHeight + 20

            RowLayout {
                id: formatHomeRow
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                anchors.leftMargin: 14
                anchors.rightMargin: 14
                spacing: 12

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    Text {
                        text: "Format /home Partition (" + installerController.selectedHomePartition + ")"
                        color: Theme.text
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontSmall
                        font.weight: Font.Bold
                    }

                    Text {
                        Layout.fillWidth: true
                        text: "Default OFF: preserves existing user data on /home. Turn ON only to format it."
                        color: Theme.textMuted
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontCaption
                        wrapMode: Text.WordWrap
                    }
                }

                Switch {
                    id: formatHomeSwitch
                    activeFocusOnTab: true
                    padding: 0
                    implicitWidth: 48
                    implicitHeight: 26
                    checked: installerController.formatHome
                    onToggled: installerController.formatHome = checked

                    indicator: Rectangle {
                        implicitWidth: 48
                        implicitHeight: 26
                        radius: 13
                        color: formatHomeSwitch.checked ? Theme.danger : Theme.surfaceHigh
                        border.width: formatHomeSwitch.activeFocus ? 2 : 1
                        border.color: formatHomeSwitch.activeFocus
                                          ? Theme.accent
                                          : (formatHomeSwitch.checked ? Theme.danger : Theme.border)

                        Rectangle {
                            x: formatHomeSwitch.checked ? (parent.width - width - 3) : 3
                            anchors.verticalCenter: parent.verticalCenter
                            width: 20
                            height: 20
                            radius: 10
                            color: formatHomeSwitch.checked ? Theme.dangerText : Theme.text
                        }
                    }
                }
            }
        }
    }

    // Selected Partition Detail Summary Card
    LeosCard {
        id: selectedPartDetailCard
        visible: (storageStep.isDedicatedMode || storageStep.isManualMode) &&
                 installerController.selectedRootPartition.length > 0
        Layout.fillWidth: true
        title: "Selected Partition Detail Summary"
        subtitle: "Verify the exact target partition before proceeding. Only this partition will be formatted for /."

        readonly property var info: installerController.selectedRootPartitionInfo

        ValidationBanner {
            visible: selectedPartDetailCard.info.containsExistingData === true
            Layout.fillWidth: true
            variant: "warning"
            title: "Existing Data Detected on Selected Partition"
            text: (selectedPartDetailCard.info.existingOsHint && selectedPartDetailCard.info.existingOsHint.length > 0
                       ? ("Detected: " + selectedPartDetailCard.info.existingOsHint + ". ")
                       : "") +
                  "Formatting " + installerController.selectedRootPartition +
                  " as " + installerController.filesystem +
                  " will permanently erase existing files on this partition. Other partitions remain untouched."
        }

        GridLayout {
            Layout.fillWidth: true
            columns: 2
            columnSpacing: 16
            rowSpacing: 6

            Text { text: "Physical Disk"; color: Theme.textMuted; font.family: Theme.fontFamily; font.pixelSize: Theme.fontSmall }
            Text { text: selectedPartDetailCard.info.parentDisk || installerController.selectedDiskPath; color: Theme.text; font.family: Theme.monoFontFamily; font.pixelSize: Theme.fontSmall; font.weight: Font.Bold }

            Text { text: "Partition ID & Number"; color: Theme.textMuted; font.family: Theme.fontFamily; font.pixelSize: Theme.fontSmall }
            Text { text: (selectedPartDetailCard.info.path || installerController.selectedRootPartition) + " (Partition #" + (selectedPartDetailCard.info.partNumber || 0) + ")"; color: Theme.text; font.family: Theme.monoFontFamily; font.pixelSize: Theme.fontSmall; font.weight: Font.Bold }

            Text { text: "Capacity / Used / Free"; color: Theme.textMuted; font.family: Theme.fontFamily; font.pixelSize: Theme.fontSmall }
            Text {
                text: {
                    var inf = selectedPartDetailCard.info
                    var s = inf.sizeDisplay || ""
                    if (inf.fsUsedDisplay && inf.fsUsedDisplay.length > 0) {
                        s += "  \u2022  Used: " + inf.fsUsedDisplay
                    }
                    if (inf.fsAvailDisplay && inf.fsAvailDisplay.length > 0) {
                        s += "  \u2022  Free: " + inf.fsAvailDisplay
                    }
                    return s
                }
                color: Theme.text
                font.family: Theme.monoFontFamily
                font.pixelSize: Theme.fontSmall
            }

            Text { text: "Existing Filesystem"; color: Theme.textMuted; font.family: Theme.fontFamily; font.pixelSize: Theme.fontSmall }
            Text { text: (selectedPartDetailCard.info.fstype && selectedPartDetailCard.info.fstype.length > 0) ? selectedPartDetailCard.info.fstype : "unformatted"; color: Theme.text; font.family: Theme.monoFontFamily; font.pixelSize: Theme.fontSmall }

            Text { text: "Proposed Filesystem"; color: Theme.textMuted; font.family: Theme.fontFamily; font.pixelSize: Theme.fontSmall }
            Text { text: installerController.filesystem; color: Theme.accent; font.family: Theme.monoFontFamily; font.pixelSize: Theme.fontSmall; font.weight: Font.Bold }

            Text { text: "Mount Point & Format Status"; color: Theme.textMuted; font.family: Theme.fontFamily; font.pixelSize: Theme.fontSmall }
            Text { text: "/  \u2022  WILL BE FORMATTED"; color: Theme.danger; font.family: Theme.monoFontFamily; font.pixelSize: Theme.fontSmall; font.weight: Font.Bold }
        }
    }

    // Independent EFI System Partition (/boot/efi) Card (shown in all partition-based modes)
    LeosCard {
        visible: storageStep.isPartitionMode
        Layout.fillWidth: true
        title: "EFI System Partition (/boot/efi)"
        subtitle: installerController.availableEfiPartitions.length > 1
                      ? "Multiple EFI System Partitions detected. Choose the ESP to mount at /boot/efi (Preserved \u2014 will NOT be formatted by default)."
                      : "Independent UEFI boot target mounted at /boot/efi (Preserved \u2014 will NOT be formatted by default)."

        Text {
            visible: installerController.availableEfiPartitions.length === 0
            Layout.fillWidth: true
            text: "No FAT32 EFI System Partition detected. UEFI partition-based installation requires an existing ESP."
            color: Theme.danger
            font.family: Theme.fontFamily
            font.pixelSize: Theme.fontSmall
            wrapMode: Text.WordWrap
        }

        ColumnLayout {
            visible: installerController.availableEfiPartitions.length > 0
            Layout.fillWidth: true
            spacing: 8

            Repeater {
                model: installerController.availableEfiPartitions

                delegate: AbstractButton {
                    id: efiCard
                    required property var modelData
                    required property int index

                    readonly property bool selected: installerController.selectedEfiPartition === modelData.path

                    Layout.fillWidth: true
                    padding: 12
                    implicitHeight: efiRow.implicitHeight + 24
                    hoverEnabled: true
                    activeFocusOnTab: true
                    onClicked: installerController.selectEfiPartition(modelData.path)

                    background: Rectangle {
                        radius: Theme.radiusBanner
                        color: efiCard.selected
                                   ? Theme.tealBg
                                   : (efiCard.hovered ? Theme.surfaceHigh : Theme.surfaceAlt)
                        border.width: efiCard.selected ? 2 : 1
                        border.color: efiCard.selected ? Theme.teal : Theme.border
                    }

                    contentItem: RowLayout {
                        id: efiRow
                        spacing: 12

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
                                    visible: efiCard.selected
                                    text: "Selected /boot/efi"
                                    variant: "teal"
                                }

                                LeosBadge {
                                    text: "Preserved \u2014 will NOT be formatted"
                                    variant: "success"
                                }

                                LeosBadge {
                                    visible: modelData.hasWindowsBootManager
                                    text: "Windows Boot Manager"
                                    variant: "accent"
                                }
                            }

                            Text {
                                Layout.fillWidth: true
                                text: "Disk: " + modelData.parentDisk +
                                      "  \u2022  FS: " + (modelData.fstype.length > 0 ? modelData.fstype : "vfat") +
                                      (modelData.uuid.length > 0 ? ("  \u2022  UUID: " + modelData.uuid) : "")
                                color: Theme.textMuted
                                font.family: Theme.monoFontFamily
                                font.pixelSize: Theme.fontCaption
                                elide: Text.ElideRight
                            }
                        }

                        LeosBadge {
                            text: modelData.sizeDisplay
                            variant: "teal"
                            monospace: true
                        }
                    }
                }
            }
        }
    }

    // Mode 4: Target Whole Disk Selector Card (Erase Entire Disk)
    LeosCard {
        visible: installerController.installMode === "erase_disk"
        Layout.fillWidth: true

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2

            Text {
                text: "Target Installation Disk (Erase Entire Disk)"
                color: Theme.text
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontH3
                font.weight: Font.Bold
            }

            Text {
                Layout.fillWidth: true
                text: installerController.selectedDiskPath.length > 0
                          ? ("Selected: " + installerController.selectedDiskPath + " (" +
                             installerController.selectedDiskSizeDisplay + ", " +
                             installerController.selectedDiskModel + ")")
                          : "No disk is pre-selected for safety. Click a disk card below."
                color: installerController.selectedDiskPath.length > 0 ? Theme.accent : Theme.textMuted
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontSmall
                wrapMode: Text.WordWrap
            }
        }

        ValidationBanner {
            Layout.fillWidth: true
            variant: "info"
            title: "Live Medium & Safety Protection Active"
            text: {
                var parts = []
                if (installerController.liveMediumDisk.length > 0) {
                    parts.push("Live boot medium (" + installerController.liveMediumDisk + ") is excluded and cannot be overwritten.")
                } else {
                    parts.push("Partitions, read-only devices, live installation media, and disks smaller than 20 GiB are automatically filtered out.")
                }
                if (installerController.excludedSmallDiskCount > 0) {
                    parts.push(installerController.excludedSmallDiskCount + " disk(s) under 20 GiB hidden.")
                }
                if (installerController.excludedReadOnlyDiskCount > 0) {
                    parts.push(installerController.excludedReadOnlyDiskCount + " read-only device(s) hidden.")
                }
                return parts.join(" ")
            }
        }

        RowLayout {
            visible: installerController.scanningDisks
            Layout.fillWidth: true
            spacing: 10

            Rectangle {
                width: 18
                height: 18
                radius: 9
                color: "transparent"
                border.width: 2
                border.color: Theme.border

                Rectangle {
                    width: 6
                    height: 6
                    radius: 3
                    color: Theme.accent
                    anchors.horizontalCenter: parent.horizontalCenter
                    anchors.top: parent.top
                    anchors.topMargin: -2
                }

                RotationAnimation on rotation {
                    running: installerController.scanningDisks
                    from: 0
                    to: 360
                    duration: 900
                    loops: Animation.Infinite
                }
            }

            Text {
                text: "Inspecting block devices (read-only)..."
                color: Theme.textMuted
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontSmall
            }
        }

        Rectangle {
            visible: !installerController.scanningDisks && installerController.availableDisks.length === 0
            Layout.fillWidth: true
            radius: Theme.radiusBanner
            color: Theme.surfaceAlt
            border.width: 1
            border.color: Theme.warningBorder
            implicitHeight: emptyCol.implicitHeight + 32

            ColumnLayout {
                id: emptyCol
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                anchors.margins: 16
                spacing: 6

                Text {
                    Layout.fillWidth: true
                    text: "No eligible writable whole disks (>= 20 GiB) detected"
                    color: Theme.warning
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontBody
                    font.weight: Font.Bold
                    wrapMode: Text.WordWrap
                }

                Text {
                    Layout.fillWidth: true
                    text: "Attach or provision a writable disk of at least 20 GiB (separate from the live ISO medium), then click Rescan disks."
                    color: Theme.textMuted
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontSmall
                    wrapMode: Text.WordWrap
                }
            }
        }

        ColumnLayout {
            visible: installerController.availableDisks.length > 0
            Layout.fillWidth: true
            spacing: 10

            Repeater {
                model: installerController.availableDisks

                delegate: AbstractButton {
                    id: diskCard
                    required property var modelData
                    required property int index

                    readonly property bool selected: installerController.selectedDiskPath === modelData.path

                    Layout.fillWidth: true
                    leftPadding: 16
                    rightPadding: 16
                    topPadding: 14
                    bottomPadding: 14
                    implicitHeight: diskRow.implicitHeight + 28
                    hoverEnabled: true
                    activeFocusOnTab: true
                    onClicked: installerController.selectDisk(modelData.path)

                    background: Rectangle {
                        radius: Theme.radiusBanner
                        color: diskCard.selected
                                   ? Theme.accentBg
                                   : (diskCard.hovered ? Theme.surfaceHigh : Theme.surfaceAlt)
                        border.width: diskCard.activeFocus ? 2 : (diskCard.selected ? 2 : 1)
                        border.color: diskCard.activeFocus || diskCard.selected
                                          ? Theme.accent
                                          : Theme.border
                    }

                    contentItem: RowLayout {
                        id: diskRow
                        spacing: 14

                        Rectangle {
                            Layout.preferredWidth: 20
                            Layout.preferredHeight: 20
                            radius: 10
                            color: diskCard.selected ? Theme.accent : "transparent"
                            border.width: 2
                            border.color: diskCard.selected ? Theme.accent : Theme.border

                            Text {
                                anchors.centerIn: parent
                                visible: diskCard.selected
                                text: "\u2713"
                                color: Theme.accentText
                                font.pixelSize: 12
                                font.weight: Font.Bold
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2

                            RowLayout {
                                spacing: 8

                                Text {
                                    text: modelData.path
                                    color: Theme.text
                                    font.family: Theme.monoFontFamily
                                    font.pixelSize: Theme.fontH3
                                    font.weight: Font.Bold
                                }

                                LeosBadge {
                                    visible: diskCard.selected
                                    text: "Selected Target"
                                    variant: "accent"
                                }
                            }

                            Text {
                                Layout.fillWidth: true
                                text: modelData.model + "  \u2022  Whole disk (GPT erase-install)"
                                color: Theme.textMuted
                                font.family: Theme.fontFamily
                                font.pixelSize: Theme.fontSmall
                                elide: Text.ElideRight
                            }
                        }

                        LeosBadge {
                            text: modelData.sizeDisplay
                            variant: diskCard.selected ? "accent" : "teal"
                            monospace: true
                        }
                    }
                }
            }
        }
    }

    // Root Filesystem (& Swap in erase_disk / unallocated modes only)
    LeosCard {
        Layout.fillWidth: true
        title: storageStep.showSwapOption ? "Root Filesystem & Swap" : "Root Filesystem"

        RowLayout {
            Layout.fillWidth: true
            spacing: 12

            Repeater {
                model: [
                    {
                        id: "ext4",
                        title: "ext4",
                        desc: "Mature, fast default Linux filesystem with low overhead."
                    },
                    {
                        id: "btrfs",
                        title: "btrfs",
                        desc: "Modern copy-on-write filesystem with snapshot capability."
                    }
                ]

                delegate: AbstractButton {
                    id: fsCard
                    required property var modelData
                    required property int index

                    readonly property bool selected: installerController.filesystem === modelData.id

                    Layout.fillWidth: true
                    padding: 12
                    implicitHeight: fsCol.implicitHeight + 24
                    hoverEnabled: true
                    activeFocusOnTab: true
                    onClicked: installerController.filesystem = modelData.id

                    background: Rectangle {
                        radius: Theme.radiusBanner
                        color: fsCard.selected
                                   ? Theme.accentBg
                                   : (fsCard.hovered ? Theme.surfaceHigh : Theme.surfaceAlt)
                        border.width: fsCard.activeFocus ? 2 : (fsCard.selected ? 2 : 1)
                        border.color: fsCard.activeFocus || fsCard.selected
                                          ? Theme.accent
                                          : Theme.border
                    }

                    contentItem: ColumnLayout {
                        id: fsCol
                        spacing: 4

                        RowLayout {
                            spacing: 8

                            Rectangle {
                                Layout.preferredWidth: 16
                                Layout.preferredHeight: 16
                                radius: 8
                                color: "transparent"
                                border.width: 2
                                border.color: fsCard.selected ? Theme.accent : Theme.border

                                Rectangle {
                                    anchors.centerIn: parent
                                    visible: fsCard.selected
                                    width: 8
                                    height: 8
                                    radius: 4
                                    color: Theme.accent
                                }
                            }

                            Text {
                                text: modelData.title
                                color: Theme.text
                                font.family: Theme.monoFontFamily
                                font.pixelSize: Theme.fontBody
                                font.weight: Font.Bold
                            }
                        }

                        Text {
                            Layout.fillWidth: true
                            text: modelData.desc
                            color: Theme.textMuted
                            font.family: Theme.fontFamily
                            font.pixelSize: Theme.fontSmall
                            wrapMode: Text.WordWrap
                        }
                    }
                }
            }
        }

        // Swap Toggle Row (ONLY shown in erase_disk and unallocated/alongside modes)
        Rectangle {
            visible: storageStep.showSwapOption
            Layout.fillWidth: true
            radius: Theme.radiusBanner
            color: Theme.surfaceAlt
            border.width: 1
            border.color: Theme.border
            implicitHeight: swapRow.implicitHeight + 24

            RowLayout {
                id: swapRow
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                anchors.leftMargin: 14
                anchors.rightMargin: 14
                spacing: 12

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    Text {
                        text: "Create Swap Partition"
                        color: Theme.text
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontBody
                        font.weight: Font.DemiBold
                    }

                    Text {
                        Layout.fillWidth: true
                        text: "Allocates a RAM-adaptive swap partition (recommended for low-RAM systems and VMware)."
                        color: Theme.textMuted
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontSmall
                        wrapMode: Text.WordWrap
                    }
                }

                Switch {
                    id: swapSwitch
                    activeFocusOnTab: true
                    padding: 0
                    implicitWidth: 48
                    implicitHeight: 26
                    checked: installerController.includeSwap
                    onToggled: installerController.includeSwap = checked

                    indicator: Rectangle {
                        implicitWidth: 48
                        implicitHeight: 26
                        radius: 13
                        color: swapSwitch.checked ? Theme.accent : Theme.surfaceHigh
                        border.width: swapSwitch.activeFocus ? 2 : 1
                        border.color: swapSwitch.activeFocus
                                          ? Theme.accent
                                          : (swapSwitch.checked ? Theme.accent : Theme.border)

                        Rectangle {
                            x: swapSwitch.checked ? (parent.width - width - 3) : 3
                            anchors.verticalCenter: parent.verticalCenter
                            width: 20
                            height: 20
                            radius: 10
                            color: swapSwitch.checked ? Theme.accentText : Theme.text
                        }
                    }
                }
            }
        }
    }

    // Performance Profile Card
    LeosCard {
        Layout.fillWidth: true
        title: "Performance Profile"
        subtitle: "Recommended for this hardware: " + installerController.recommendedProfile + "."

        GridLayout {
            Layout.fillWidth: true
            columns: 2
            columnSpacing: 12
            rowSpacing: 10

            Repeater {
                model: [
                    {
                        id: "Ultra Lite",
                        desc: "Minimal desktop effects for constrained or older hardware."
                    },
                    {
                        id: "Balanced",
                        desc: "Crisp LEOS animations with balanced CPU/GPU usage."
                    },
                    {
                        id: "Cinematic",
                        desc: "Full blur, transitions, and visual polish for modern GPUs."
                    },
                    {
                        id: "Custom",
                        desc: "Start with defaults and tune Hyprland effects manually."
                    }
                ]

                delegate: AbstractButton {
                    id: profCard
                    required property var modelData
                    required property int index

                    readonly property bool selected: installerController.performanceProfile === modelData.id
                    readonly property bool recommended: installerController.recommendedProfile === modelData.id

                    Layout.fillWidth: true
                    padding: 12
                    implicitHeight: profInner.implicitHeight + 24
                    hoverEnabled: true
                    activeFocusOnTab: true
                    onClicked: installerController.performanceProfile = modelData.id

                    background: Rectangle {
                        radius: Theme.radiusBanner
                        color: profCard.selected
                                   ? Theme.accentBg
                                   : (profCard.hovered ? Theme.surfaceHigh : Theme.surfaceAlt)
                        border.width: profCard.activeFocus ? 2 : (profCard.selected ? 2 : 1)
                        border.color: profCard.activeFocus || profCard.selected
                                          ? Theme.accent
                                          : Theme.border
                    }

                    contentItem: ColumnLayout {
                        id: profInner
                        spacing: 4

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8

                            Text {
                                Layout.fillWidth: true
                                text: modelData.id
                                color: Theme.text
                                font.family: Theme.fontFamily
                                font.pixelSize: Theme.fontBody
                                font.weight: Font.Bold
                            }

                            LeosBadge {
                                visible: profCard.recommended
                                text: "Recommended"
                                variant: "teal"
                            }
                        }

                        Text {
                            Layout.fillWidth: true
                            text: modelData.desc
                            color: Theme.textMuted
                            font.family: Theme.fontFamily
                            font.pixelSize: Theme.fontSmall
                            wrapMode: Text.WordWrap
                        }
                    }
                }
            }
        }
    }
}
