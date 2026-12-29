import QtQuick
import QtQuick.Window
import QtQuick.Layouts
import QtQuick.Controls

ApplicationWindow {
    id: root

    width: 1120
    height: 740
    minimumWidth: 880
    minimumHeight: 580
    visible: true
    color: Theme.bg
    title: "Mark Linux Installer"

    font.family: Theme.fontFamily
    font.pixelSize: Theme.fontBody

    readonly property bool isInstalling: installerController.installState === "running"
    readonly property bool showProgressView: installerController.installState !== "idle"

    onClosing: function(close) {
        if (root.isInstalling) {
            close.accepted = false
        }
    }

    Shortcut {
        sequence: "Alt+Left"
        enabled: !root.showProgressView && installerController.currentStep > 0
        onActivated: installerController.goBack()
    }

    Shortcut {
        sequence: "Alt+Right"
        enabled: !root.showProgressView &&
                 installerController.currentStep < installerController.totalSteps - 1 &&
                 installerController.currentStepValid
        onActivated: installerController.goNext()
    }

    Connections {
        target: installerController
        function onCurrentStepChanged() {
            contentFlickable.contentY = 0
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // Client-Side Top Bar (optimized for QT_WAYLAND_DISABLE_WINDOWDECORATION=1)
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 48
            color: Theme.surface

            MouseArea {
                anchors.fill: parent
                onPressed: root.startSystemMove()
            }

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 18
                anchors.rightMargin: 12
                spacing: 12

                Rectangle {
                    width: 10
                    height: 10
                    radius: 5
                    color: Theme.accent
                }

                Text {
                    text: installerController.osName + " Installer"
                    color: Theme.text
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontBody
                    font.weight: Font.Bold
                }

                LeosBadge {
                    text: installerController.osVersion
                    variant: "accent"
                    monospace: true
                }

                Item {
                    Layout.fillWidth: true
                }

                LeosBadge {
                    text: root.showProgressView
                              ? (installerController.installState === "running"
                                     ? ("Installing \u2022 " + installerController.installPercent + "%")
                                     : (installerController.installState === "succeeded"
                                            ? "Complete"
                                            : "Failed"))
                              : ("Step " + (installerController.currentStep + 1) + " of " + installerController.totalSteps)
                    variant: root.showProgressView
                                 ? (installerController.installState === "failed"
                                        ? "danger"
                                        : (installerController.installState === "succeeded" ? "success" : "accent"))
                                 : "muted"
                }

                LeosButton {
                    text: "\u2014"
                    variant: "ghost"
                    compact: true
                    leftPadding: 0
                    rightPadding: 0
                    implicitWidth: 34
                    implicitHeight: 30
                    onClicked: root.showMinimized()
                }

                LeosButton {
                    text: "\u2715"
                    variant: "ghost"
                    compact: true
                    leftPadding: 0
                    rightPadding: 0
                    implicitWidth: 34
                    implicitHeight: 30
                    enabled: !root.isInstalling
                    onClicked: root.close()
                }
            }

            Rectangle {
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                height: 1
                color: Theme.border
            }
        }

        // Main Split: Fixed Left Sidebar (240px) + Right Content Pane
        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            // Left Step Navigation Sidebar
            Rectangle {
                Layout.preferredWidth: 240
                Layout.minimumWidth: 240
                Layout.maximumWidth: 240
                Layout.fillHeight: true
                color: Theme.surface

                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 14
                    spacing: 6

                    Text {
                        Layout.leftMargin: 6
                        Layout.topMargin: 4
                        Layout.bottomMargin: 6
                        text: "INSTALLATION STEPS"
                        color: Theme.textMuted
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontCaption
                        font.weight: Font.Bold
                        font.letterSpacing: 1.1
                    }

                    Repeater {
                        model: installerController.stepTitles

                        delegate: AbstractButton {
                            id: stepItem
                            required property var modelData
                            required property int index

                            readonly property bool _validationDep: installerController.currentStepValid ||
                                                                   installerController.allStepsValid ||
                                                                   installerController.eraseConfirmed
                            readonly property bool isCurrent: !root.showProgressView && installerController.currentStep === index
                            readonly property bool isDone: {
                                var _dep = _validationDep
                                var current = installerController.currentStep
                                return (_dep || !_dep) &&
                                       ((root.showProgressView && installerController.installState === "succeeded") ||
                                        (index < current && installerController.isStepValid(index)))
                            }
                            readonly property bool reachable: {
                                var _dep = _validationDep
                                var _step = installerController.currentStep
                                return (_dep || !_dep) && (_step >= 0) &&
                                       !root.showProgressView && installerController.canNavigateToStep(index)
                            }
                            readonly property string subtitleText: {
                                // Reference reactive properties so sidebar snippets stay live
                                var _r = installerController.locale
                                var _tz = installerController.timezone
                                var _kb = installerController.keyboardLayout + installerController.keyboardVariant
                                var _u = installerController.username
                                var _d = installerController.selectedDiskPath +
                                         installerController.filesystem +
                                         installerController.installMode +
                                         installerController.selectedRootPartition +
                                         installerController.expectedConfirmationWord
                                var _f = installerController.selectedFreeSizeBytes
                                var _e = installerController.eraseConfirmed
                                return (_r.length + _tz.length + _kb.length + _u.length + _d.length >= 0 &&
                                        _f >= -1 && (_e || !_e))
                                           ? installerController.stepSummary(index)
                                           : ""
                            }

                            Layout.fillWidth: true
                            implicitHeight: 54
                            leftPadding: 12
                            rightPadding: 10
                            topPadding: 0
                            bottomPadding: 0
                            hoverEnabled: true
                            enabled: reachable
                            activeFocusOnTab: reachable
                            onClicked: installerController.goToStep(index)

                            background: Rectangle {
                                radius: Theme.radiusInput
                                color: stepItem.isCurrent
                                           ? Theme.accentBg
                                           : (stepItem.hovered && stepItem.enabled ? Theme.surfaceAlt : "transparent")
                                border.width: stepItem.activeFocus ? 2 : (stepItem.isCurrent ? 1 : 0)
                                border.color: stepItem.activeFocus
                                                  ? Theme.accent
                                                  : (stepItem.isCurrent ? Theme.accentBorder : "transparent")

                                Rectangle {
                                    visible: stepItem.isCurrent
                                    anchors.left: parent.left
                                    anchors.top: parent.top
                                    anchors.bottom: parent.bottom
                                    anchors.topMargin: 8
                                    anchors.bottomMargin: 8
                                    width: 3
                                    radius: 2
                                    color: Theme.accent
                                }
                            }

                            contentItem: RowLayout {
                                spacing: 10

                                Rectangle {
                                    Layout.preferredWidth: 24
                                    Layout.preferredHeight: 24
                                    radius: 12
                                    color: stepItem.isCurrent
                                               ? Theme.accent
                                               : (stepItem.isDone ? Theme.successBg : Theme.surfaceHigh)
                                    border.width: 1
                                    border.color: stepItem.isCurrent
                                                      ? Theme.accent
                                                      : (stepItem.isDone ? Theme.success : Theme.border)

                                    Text {
                                        anchors.centerIn: parent
                                        text: stepItem.isDone ? "\u2713" : String(index + 1)
                                        color: stepItem.isCurrent
                                                   ? Theme.accentText
                                                   : (stepItem.isDone ? Theme.success : Theme.textMuted)
                                        font.family: Theme.monoFontFamily
                                        font.pixelSize: Theme.fontCaption
                                        font.weight: Font.Bold
                                    }
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 1

                                    Text {
                                        Layout.fillWidth: true
                                        text: modelData
                                        color: stepItem.isCurrent
                                                   ? Theme.text
                                                   : (stepItem.enabled ? Theme.text : Theme.textMuted)
                                        font.family: Theme.fontFamily
                                        font.pixelSize: Theme.fontSmall
                                        font.weight: stepItem.isCurrent ? Font.Bold : Font.DemiBold
                                        elide: Text.ElideRight
                                    }

                                    Text {
                                        Layout.fillWidth: true
                                        text: stepItem.subtitleText
                                        color: stepItem.isCurrent ? Theme.accent : Theme.textMuted
                                        font.family: Theme.monoFontFamily
                                        font.pixelSize: Theme.fontCaption
                                        elide: Text.ElideRight
                                    }
                                }
                            }
                        }
                    }

                    Item {
                        Layout.fillHeight: true
                    }

                    // Sidebar Footer Status
                    Rectangle {
                        Layout.fillWidth: true
                        radius: Theme.radiusBanner
                        color: Theme.surfaceAlt
                        border.width: 1
                        border.color: Theme.border
                        implicitHeight: footerCol.implicitHeight + 20

                        ColumnLayout {
                            id: footerCol
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            anchors.margins: 10
                            spacing: 6

                            RowLayout {
                                spacing: 6
                                LeosBadge {
                                    text: installerController.firmwareMode
                                    variant: "teal"
                                }
                            }

                            Text {
                                objectName: "sidebarFooterStatus"
                                Layout.fillWidth: true
                                text: root.isInstalling
                                          ? ("Writing to " + installerController.installTargetSummary + "...")
                                          : ("Live session read-only until " + installerController.expectedConfirmationWord + " confirmed.")
                                color: Theme.textMuted
                                font.family: Theme.fontFamily
                                font.pixelSize: Theme.fontCaption
                                wrapMode: Text.WordWrap
                            }
                        }
                    }
                }

                Rectangle {
                    anchors.top: parent.top
                    anchors.bottom: parent.bottom
                    anchors.right: parent.right
                    width: 1
                    color: Theme.border
                }
            }

            // Right Pane: Wizard Steps OR Live Installation Progress
            ColumnLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true
                spacing: 0

                // Active Install / Completion / Failure View
                Item {
                    visible: root.showProgressView
                    Layout.fillWidth: true
                    Layout.fillHeight: true

                    InstallProgressStep {
                        anchors.fill: parent
                        anchors.margins: 28
                    }
                }

                // Scrollable Wizard Step Content
                Flickable {
                    id: contentFlickable
                    visible: !root.showProgressView
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    clip: true
                    contentWidth: width
                    contentHeight: stepHost.height + 56
                    boundsBehavior: Flickable.StopAtBounds

                    ScrollBar.vertical: ScrollBar {
                        policy: ScrollBar.AsNeeded
                    }

                    Item {
                        id: stepHost
                        width: Math.min(contentFlickable.width - 56, 820)
                        x: Math.max(28, Math.round((contentFlickable.width - width) / 2))
                        y: 24
                        height: activeStepItem ? activeStepItem.implicitHeight : 0

                        readonly property Item activeStepItem: {
                            switch (installerController.currentStep) {
                            case 0: return welcomeStepItem
                            case 1: return regionStepItem
                            case 2: return timezoneStepItem
                            case 3: return keyboardStepItem
                            case 4: return identityStepItem
                            case 5: return storageStepItem
                            default: return reviewStepItem
                            }
                        }

                        WelcomeStep {
                            id: welcomeStepItem
                            objectName: "welcomeStepItem"
                            visible: installerController.currentStep === 0
                            width: parent.width
                        }
                        RegionStep {
                            id: regionStepItem
                            visible: installerController.currentStep === 1
                            width: parent.width
                        }
                        TimezoneStep {
                            id: timezoneStepItem
                            visible: installerController.currentStep === 2
                            width: parent.width
                        }
                        KeyboardStep {
                            id: keyboardStepItem
                            visible: installerController.currentStep === 3
                            width: parent.width
                        }
                        IdentityStep {
                            id: identityStepItem
                            visible: installerController.currentStep === 4
                            width: parent.width
                        }
                        StorageStep {
                            id: storageStepItem
                            visible: installerController.currentStep === 5
                            width: parent.width
                        }
                        ReviewStep {
                            id: reviewStepItem
                            visible: installerController.currentStep === 6
                            width: parent.width
                        }
                    }
                }

                // Pinned Bottom Navigation Bar
                Rectangle {
                    visible: !root.showProgressView
                    Layout.fillWidth: true
                    Layout.preferredHeight: 68
                    color: Theme.surface

                    Rectangle {
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.top: parent.top
                        height: 1
                        color: Theme.border
                    }

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 24
                        anchors.rightMargin: 24
                        spacing: 16

                        LeosButton {
                            text: "\u2190 Back"
                            variant: "secondary"
                            enabled: installerController.currentStep > 0
                            onClicked: installerController.goBack()
                        }

                        // Step Progress Dots + Label
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 4

                            RowLayout {
                                Layout.alignment: Qt.AlignHCenter
                                spacing: 6

                                Repeater {
                                    model: installerController.totalSteps

                                    delegate: Rectangle {
                                        required property int index
                                        width: index === installerController.currentStep ? 22 : 8
                                        height: 8
                                        radius: 4
                                        color: index === installerController.currentStep
                                                   ? Theme.accent
                                                   : (index < installerController.currentStep
                                                          ? Theme.success
                                                          : Theme.surfaceHigh)
                                    }
                                }
                            }

                            Text {
                                Layout.alignment: Qt.AlignHCenter
                                text: "Step " + (installerController.currentStep + 1) + " of " +
                                      installerController.totalSteps + " \u2014 " +
                                      installerController.stepTitles[installerController.currentStep]
                                color: Theme.textMuted
                                font.family: Theme.fontFamily
                                font.pixelSize: Theme.fontCaption
                            }
                        }

                        LeosButton {
                            visible: installerController.currentStep < installerController.totalSteps - 1
                            text: "Continue \u2192"
                            variant: "primary"
                            enabled: installerController.currentStepValid
                            onClicked: installerController.goNext()
                        }

                        LeosButton {
                            objectName: "finalInstallButton"
                            visible: installerController.currentStep === installerController.totalSteps - 1
                            text: installerController.installMode === "erase_disk"
                                      ? "Erase Disk & Install"
                                      : (installerController.installMode === "existing_partition"
                                             ? "Format Partition & Install"
                                             : "Install Mark Linux")
                            variant: installerController.installMode === "erase_disk" ? "danger" : "primary"
                            enabled: installerController.canStartInstall
                            onClicked: installerController.startInstall()
                        }
                    }
                }
            }
        }
    }
}
