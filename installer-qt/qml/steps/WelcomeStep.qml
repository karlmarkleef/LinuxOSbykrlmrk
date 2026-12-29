import QtQuick
import QtQuick.Layouts
import QtQuick.Controls

ColumnLayout {
    id: welcomeStep
    spacing: Theme.space4

    // Hero Banner Card
    Rectangle {
        Layout.fillWidth: true
        radius: Theme.radiusCard
        color: Theme.surface
        border.width: 1
        border.color: Theme.accentBorder
        implicitHeight: heroRow.implicitHeight + 44

        // Subtle top lime accent strip
        Rectangle {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            height: 3
            radius: 2
            color: Theme.accent
        }

        RowLayout {
            id: heroRow
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            anchors.leftMargin: 24
            anchors.rightMargin: 24
            spacing: 20

            Rectangle {
                Layout.preferredWidth: 78
                Layout.preferredHeight: 78
                radius: 16
                color: Theme.accentBg
                border.width: 2
                border.color: Theme.accent
                clip: true

                Image {
                    anchors.fill: parent
                    anchors.margins: 3
                    visible: installerController.hasLogo
                    source: installerController.hasLogo ? installerController.logoUrl : ""
                    fillMode: Image.PreserveAspectCrop
                    smooth: true
                }

                Text {
                    anchors.centerIn: parent
                    visible: !installerController.hasLogo
                    text: "ML"
                    color: Theme.accent
                    font.family: Theme.fontFamily
                    font.pixelSize: 28
                    font.weight: Font.Black
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 8

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10

                    Text {
                        text: "Welcome to " + installerController.osName
                        color: Theme.text
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontH1
                        font.weight: Font.Bold
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }

                    LeosBadge {
                        text: installerController.osVersion
                        variant: "accent"
                        monospace: true
                    }
                }

                Text {
                    Layout.fillWidth: true
                    text: "This guided wizard installs Mark Linux onto a dedicated OS partition, a custom manual layout, unallocated GPT space, or a dedicated whole disk. Your live session stays read-only, and no storage changes occur until you explicitly confirm on the final Review screen."
                    color: Theme.textMuted
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontBody
                    wrapMode: Text.WordWrap
                }
            }
        }
    }

    // Read-Only Machine Summary Card
    LeosCard {
        Layout.fillWidth: true
        title: "Detected Hardware Summary"
        subtitle: "Read-only diagnostics gathered from this live environment."

        GridLayout {
            Layout.fillWidth: true
            columns: 2
            columnSpacing: 14
            rowSpacing: 12

            Rectangle {
                Layout.fillWidth: true
                radius: Theme.radiusBanner
                color: Theme.surfaceAlt
                border.width: 1
                border.color: Theme.border
                implicitHeight: cpuCol.implicitHeight + 24

                ColumnLayout {
                    id: cpuCol
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.margins: 12
                    spacing: 4

                    Text {
                        text: "PROCESSOR"
                        color: Theme.textMuted
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontCaption
                        font.weight: Font.Bold
                        font.letterSpacing: 0.8
                    }
                    Text {
                        Layout.fillWidth: true
                        text: installerController.cpuModel
                        color: Theme.text
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontBody
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                    }
                    Text {
                        text: installerController.cpuThreads + " logical threads"
                        color: Theme.textMuted
                        font.family: Theme.monoFontFamily
                        font.pixelSize: Theme.fontSmall
                    }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                radius: Theme.radiusBanner
                color: Theme.surfaceAlt
                border.width: 1
                border.color: Theme.border
                implicitHeight: ramCol.implicitHeight + 24

                ColumnLayout {
                    id: ramCol
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.margins: 12
                    spacing: 4

                    Text {
                        text: "MEMORY"
                        color: Theme.textMuted
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontCaption
                        font.weight: Font.Bold
                        font.letterSpacing: 0.8
                    }
                    Text {
                        Layout.fillWidth: true
                        text: installerController.ramDisplay
                        color: Theme.text
                        font.family: Theme.monoFontFamily
                        font.pixelSize: Theme.fontH3
                        font.weight: Font.Bold
                    }
                    Text {
                        text: "Detected from /proc/meminfo"
                        color: Theme.textMuted
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontSmall
                    }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                radius: Theme.radiusBanner
                color: Theme.surfaceAlt
                border.width: 1
                border.color: Theme.border
                implicitHeight: fwCol.implicitHeight + 24

                ColumnLayout {
                    id: fwCol
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.margins: 12
                    spacing: 4

                    Text {
                        text: "FIRMWARE MODE"
                        color: Theme.textMuted
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontCaption
                        font.weight: Font.Bold
                        font.letterSpacing: 0.8
                    }
                    RowLayout {
                        spacing: 8
                        Text {
                            text: installerController.firmwareMode
                            color: Theme.text
                            font.family: Theme.fontFamily
                            font.pixelSize: Theme.fontBody
                            font.weight: Font.Bold
                        }
                        LeosBadge {
                            text: "GRUB Dual-Mode"
                            variant: "teal"
                        }
                    }
                    Text {
                        Layout.fillWidth: true
                        text: "UEFI partition modes reuse your existing EFI System Partition; Full-Disk Erase installs both UEFI and Legacy BIOS boot paths."
                        color: Theme.textMuted
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontSmall
                        wrapMode: Text.WordWrap
                    }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                radius: Theme.radiusBanner
                color: Theme.surfaceAlt
                border.width: 1
                border.color: Theme.border
                implicitHeight: profCol.implicitHeight + 24

                ColumnLayout {
                    id: profCol
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.margins: 12
                    spacing: 4

                    Text {
                        text: "RECOMMENDED PROFILE"
                        color: Theme.textMuted
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontCaption
                        font.weight: Font.Bold
                        font.letterSpacing: 0.8
                    }
                    RowLayout {
                        spacing: 8
                        LeosBadge {
                            text: installerController.recommendedProfile
                            variant: "accent"
                        }
                    }
                    Text {
                        Layout.fillWidth: true
                        text: "Suggested by mark-hardware; customizable on Storage & System."
                        color: Theme.textMuted
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontSmall
                        wrapMode: Text.WordWrap
                    }
                }
            }
        }
    }

    // What Will Happen Card
    LeosCard {
        Layout.fillWidth: true
        title: "What This Installer Will Configure"
        subtitle: "Deterministic offline installation copied directly from the live Mark Linux image."

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 10

            Repeater {
                model: [
                    {
                        badge: "MODES",
                        title: "Dedicated OS Partition, Manual, Unallocated & Full-Disk",
                        desc: "Supports Dedicated OS Partition (formats only one chosen partition while preserving other OS/data partitions and reusing the existing EFI System Partition), Manual Layout (/ plus optional preserved /home), Unallocated Space (additive GPT partition creation), and Full-Disk Erase."
                    },
                    {
                        badge: "GRUB",
                        title: "Safe Bootloader Integration",
                        desc: "Rebuilds initramfs presets and registers Mark Linux in UEFI GRUB while preserving existing EFI System Partitions and OS bootloaders in partition modes, or installs dual-mode UEFI + Legacy BIOS GRUB in Full-Disk Erase mode."
                    },
                    {
                        badge: "LEOS",
                        title: "MAI, Waydroid & Desktop Preserved",
                        desc: "Copies the complete Mark Linux desktop environment, MAI runtime, and Waydroid binder support offline while removing live-only autologin and polkit rules."
                    }
                ]

                delegate: Rectangle {
                    required property var modelData
                    Layout.fillWidth: true
                    radius: Theme.radiusBanner
                    color: Theme.surfaceAlt
                    border.width: 1
                    border.color: Theme.border
                    implicitHeight: itemRow.implicitHeight + 20

                    RowLayout {
                        id: itemRow
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.margins: 12
                        spacing: 12

                        LeosBadge {
                            text: modelData.badge
                            variant: "accent"
                            monospace: true
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2

                            Text {
                                Layout.fillWidth: true
                                text: modelData.title
                                color: Theme.text
                                font.family: Theme.fontFamily
                                font.pixelSize: Theme.fontBody
                                font.weight: Font.DemiBold
                                wrapMode: Text.WordWrap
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

    // Scope & Storage Preparation Notes Card
    LeosCard {
        Layout.fillWidth: true
        title: "Scope & Storage Notes"
        subtitle: "Mark Linux " + installerController.osVersion + " supports partition-scoped and full-disk installation with strict safety guards."

        Flow {
            Layout.fillWidth: true
            spacing: 8

            LeosBadge { text: "Dedicated OS Partition"; variant: "teal" }
            LeosBadge { text: "Manual Layout (/ & /home)"; variant: "teal" }
            LeosBadge { text: "Unallocated Space"; variant: "teal" }
            LeosBadge { text: "Full-Disk Erase"; variant: "teal" }
            LeosBadge { text: "In-place resizing via GParted beforehand"; variant: "warning" }
            LeosBadge { text: "LVM / LUKS deferred"; variant: "warning" }
        }

        Text {
            Layout.fillWidth: true
            text: "Provide at least 20 GiB via a dedicated partition, unallocated GPT space, or a whole disk. In-place partition shrinking or resizing is done beforehand with GParted if needed. Protected OS partitions, mounted filesystems, EFI System Partitions, and the live installation medium are automatically detected and protected from accidental erasure."
            color: Theme.textMuted
            font.family: Theme.fontFamily
            font.pixelSize: Theme.fontSmall
            wrapMode: Text.WordWrap
        }
    }
}
