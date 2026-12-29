import QtQuick
import QtQuick.Layouts
import QtQuick.Controls

ColumnLayout {
    id: progressStep
    spacing: Theme.space4

    readonly property bool isRunning: installerController.installState === "running"
    readonly property bool isSucceeded: installerController.installState === "succeeded"
    readonly property bool isFailed: installerController.installState === "failed"

    // Status Hero Card
    Rectangle {
        Layout.fillWidth: true
        radius: Theme.radiusCard
        color: isFailed ? Theme.dangerBg : (isSucceeded ? Theme.successBg : Theme.surface)
        border.width: 1
        border.color: isFailed ? Theme.dangerBorder : (isSucceeded ? Theme.successBorder : Theme.accentBorder)
        implicitHeight: statusCol.implicitHeight + 44

        ColumnLayout {
            id: statusCol
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            anchors.margins: 22
            spacing: 14

            RowLayout {
                Layout.fillWidth: true
                spacing: 16

                // Spinner (running) or status emblem (succeeded / failed)
                Item {
                    Layout.preferredWidth: 48
                    Layout.preferredHeight: 48

                    // Running spinner
                    Rectangle {
                        visible: progressStep.isRunning
                        anchors.fill: parent
                        radius: 24
                        color: "transparent"
                        border.width: 3
                        border.color: Theme.surfaceHigh

                        Rectangle {
                            width: 10
                            height: 10
                            radius: 5
                            color: Theme.accent
                            anchors.horizontalCenter: parent.horizontalCenter
                            anchors.top: parent.top
                            anchors.topMargin: -3
                        }

                        RotationAnimation on rotation {
                            running: progressStep.isRunning
                            from: 0
                            to: 360
                            duration: 1000
                            loops: Animation.Infinite
                        }
                    }

                    // Success checkmark circle
                    Rectangle {
                        visible: progressStep.isSucceeded
                        anchors.fill: parent
                        radius: 24
                        color: Theme.success

                        Text {
                            anchors.centerIn: parent
                            text: "\u2713"
                            color: Theme.accentText
                            font.pixelSize: 24
                            font.weight: Font.Black
                        }
                    }

                    // Failure icon circle
                    Rectangle {
                        visible: progressStep.isFailed
                        anchors.fill: parent
                        radius: 24
                        color: Theme.danger

                        Text {
                            anchors.centerIn: parent
                            text: "!"
                            color: Theme.dangerText
                            font.pixelSize: 24
                            font.weight: Font.Black
                        }
                    }
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 4

                    Text {
                        Layout.fillWidth: true
                        text: {
                            if (progressStep.isSucceeded) return "Installation Complete"
                            if (progressStep.isFailed) return "Installation Failed"
                            if (installerController.cancelRequested) return "Cancelling Installation..."
                            return "Installing Mark Linux..."
                        }
                        color: Theme.text
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontH1
                        font.weight: Font.Bold
                        wrapMode: Text.WordWrap
                    }

                    Text {
                        objectName: "progressStatusSubtitle"
                        Layout.fillWidth: true
                        text: {
                            if (progressStep.isSucceeded) {
                                return "Mark Linux has been installed to " + installerController.installTargetSummary +
                                       " for account @" + installerController.username +
                                       ". Remove the live installation medium and reboot to start your new system."
                            }
                            if (progressStep.isFailed) {
                                return installerController.installError.length > 0
                                           ? installerController.installError
                                           : "The installation backend exited with an error. Inspect the log below for details."
                            }
                            return installerController.installPhase
                        }
                        color: progressStep.isFailed ? Theme.danger : Theme.textMuted
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontBody
                        wrapMode: Text.WordWrap
                    }
                }

                Text {
                    visible: progressStep.isRunning || progressStep.isSucceeded
                    text: installerController.installPercent + "%"
                    color: progressStep.isSucceeded ? Theme.success : Theme.accent
                    font.family: Theme.monoFontFamily
                    font.pixelSize: 26
                    font.weight: Font.Bold
                }
            }

            // Animated Progress Bar
            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 10
                radius: Theme.radiusPill
                color: Theme.surfaceHigh
                clip: true

                Rectangle {
                    height: parent.height
                    radius: Theme.radiusPill
                    width: Math.max(
                        progressStep.isRunning ? 16 : 0,
                        Math.round(parent.width * (installerController.installPercent / 100.0)))
                    color: progressStep.isFailed
                               ? Theme.danger
                               : (progressStep.isSucceeded ? Theme.success : Theme.accent)

                    Behavior on width {
                        NumberAnimation {
                            duration: 240
                            easing.type: Easing.OutCubic
                        }
                    }
                }
            }

            ValidationBanner {
                objectName: "progressTargetWarning"
                visible: progressStep.isRunning
                Layout.fillWidth: true
                variant: "warning"
                text: "Do not power off your computer or close this window while Mark Linux is being written to " +
                      installerController.installTargetSummary + "."
            }
        }
    }

    // Live Monospace Output Log
    LeosCard {
        Layout.fillWidth: true
        Layout.fillHeight: true
        title: "Installation Log"
        subtitle: "Live output streamed from the privileged installer backend."

        Rectangle {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.minimumHeight: 240
            radius: Theme.radiusBanner
            color: Theme.bg
            border.width: 1
            border.color: Theme.border
            clip: true

            ScrollView {
                anchors.fill: parent
                anchors.margins: 8
                clip: true

                TextArea {
                    id: logArea
                    readOnly: true
                    selectByMouse: true
                    wrapMode: TextArea.WrapAnywhere
                    color: Theme.text
                    selectionColor: Theme.accent
                    selectedTextColor: Theme.accentText
                    font.family: Theme.monoFontFamily
                    font.pixelSize: Theme.fontSmall
                    text: installerController.installLog.length > 0
                              ? installerController.installLog
                              : "Waiting for installer backend output..."
                    background: Item {}
                    onTextChanged: {
                        cursorPosition = length
                    }
                }
            }
        }
    }

    // Running / Completion / Failure Action Footer
    RowLayout {
        Layout.fillWidth: true
        visible: progressStep.isRunning || progressStep.isSucceeded || progressStep.isFailed
        spacing: 12

        LeosButton {
            visible: progressStep.isSucceeded || progressStep.isFailed
            text: "Close"
            variant: "secondary"
            onClicked: Qt.quit()
        }

        Item {
            Layout.fillWidth: true
        }

        LeosButton {
            objectName: "cancelInstallButton"
            visible: progressStep.isRunning
            text: installerController.cancelRequested
                      ? "Cancelling & cleaning up mounts..."
                      : "Cancel Installation"
            variant: "danger"
            enabled: !installerController.cancelRequested
            onClicked: installerController.cancelInstall()
        }

        LeosButton {
            visible: progressStep.isFailed
            text: "Return to Review"
            variant: "primary"
            onClicked: installerController.returnToReview()
        }

        LeosButton {
            visible: progressStep.isSucceeded
            text: "Reboot Now"
            variant: "primary"
            onClicked: installerController.rebootSystem()
        }
    }
}
