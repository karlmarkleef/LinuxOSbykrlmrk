import QtQuick
import QtQuick.Layouts
import QtQuick.Controls

ColumnLayout {
    id: keyboardStep
    spacing: Theme.space4

    StepHeader {
        Layout.fillWidth: true
        kicker: "Step 4 of 7"
        title: "Keyboard"
        subtitle: "Configure the Linux console keymap and Hyprland / Wayland keyboard layout and variant."
    }

    ValidationBanner {
        Layout.fillWidth: true
        title: "Invalid Keyboard Configuration"
        text: installerController.keyboardValidationError
        variant: "danger"
    }

    // Keyboard Layout Selector
    LeosCard {
        Layout.fillWidth: true
        title: "Keyboard Layout"
        subtitle: "Selected: " + installerController.keyboardLayoutLabel

        LeosTextField {
            id: kbSearchField
            Layout.fillWidth: true
            placeholderText: "Search keyboard layout (e.g. Vietnamese, vn, English, us, German, de)..."
            text: installerController.keyboardSearchQuery
            onTextEdited: {
                if (installerController.keyboardSearchQuery !== text) {
                    installerController.keyboardSearchQuery = text
                }
            }
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 210
            radius: Theme.radiusBanner
            color: Theme.surfaceAlt
            border.width: 1
            border.color: Theme.border
            clip: true

            ListView {
                id: kbListView
                anchors.fill: parent
                anchors.margins: 6
                spacing: 4
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                model: installerController.filteredKeyboardLayouts
                ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

                delegate: AbstractButton {
                    id: kbRow
                    required property var modelData
                    required property int index

                    readonly property bool selected: installerController.keyboardLayout === modelData.id

                    width: ListView.view ? (ListView.view.width - 12) : 200
                    height: 42
                    leftPadding: 12
                    rightPadding: 12
                    topPadding: 0
                    bottomPadding: 0
                    hoverEnabled: true
                    activeFocusOnTab: true
                    onClicked: installerController.keyboardLayout = modelData.id

                    background: Rectangle {
                        radius: Theme.radiusInput
                        color: kbRow.selected
                                   ? Theme.accentBg
                                   : (kbRow.hovered ? Theme.surfaceHigh : "transparent")
                        border.width: kbRow.activeFocus ? 2 : (kbRow.selected ? 1 : 0)
                        border.color: kbRow.activeFocus
                                          ? Theme.accent
                                          : (kbRow.selected ? Theme.accentBorder : "transparent")
                    }

                    contentItem: RowLayout {
                        spacing: 10

                        Rectangle {
                            Layout.preferredWidth: 18
                            Layout.preferredHeight: 18
                            radius: 9
                            color: kbRow.selected ? Theme.accent : "transparent"
                            border.width: 2
                            border.color: kbRow.selected ? Theme.accent : Theme.border

                            Text {
                                anchors.centerIn: parent
                                visible: kbRow.selected
                                text: "\u2713"
                                color: Theme.accentText
                                font.pixelSize: 11
                                font.weight: Font.Bold
                            }
                        }

                        Text {
                            Layout.fillWidth: true
                            text: modelData.label
                            color: Theme.text
                            font.family: Theme.fontFamily
                            font.pixelSize: Theme.fontBody
                            font.weight: kbRow.selected ? Font.Bold : Font.Medium
                            elide: Text.ElideRight
                        }

                        LeosBadge {
                            text: modelData.id
                            variant: kbRow.selected ? "accent" : "muted"
                            monospace: true
                        }
                    }
                }
            }

            Text {
                anchors.centerIn: parent
                visible: installerController.filteredKeyboardLayouts.length === 0
                text: "No supported keyboard layouts match your search."
                color: Theme.textMuted
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontBody
            }
        }
    }

    // Dynamic Keyboard Variant Selector
    LeosCard {
        Layout.fillWidth: true
        title: "Keyboard Variant"
        subtitle: "Optional XKB variant for " + installerController.keyboardLayoutLabel + "."

        Flow {
            Layout.fillWidth: true
            spacing: 8

            Repeater {
                model: installerController.availableKeyboardVariants

                delegate: AbstractButton {
                    id: varChip
                    required property var modelData
                    required property int index

                    readonly property bool selected: installerController.keyboardVariant === modelData.id

                    hoverEnabled: true
                    activeFocusOnTab: true
                    leftPadding: 13
                    rightPadding: 13
                    topPadding: 0
                    bottomPadding: 0
                    implicitWidth: varChipText.implicitWidth + 26
                    implicitHeight: 36
                    onClicked: installerController.keyboardVariant = modelData.id

                    background: Rectangle {
                        radius: Theme.radiusPill
                        color: varChip.selected
                                   ? Theme.accentBg
                                   : (varChip.hovered ? Theme.surfaceHigh : Theme.surfaceAlt)
                        border.width: varChip.activeFocus ? 2 : 1
                        border.color: varChip.activeFocus || varChip.selected
                                          ? Theme.accent
                                          : Theme.border
                    }

                    contentItem: Text {
                        id: varChipText
                        text: modelData.id.length > 0
                                  ? (modelData.label + " (" + modelData.id + ")")
                                  : modelData.label
                        color: varChip.selected ? Theme.accent : Theme.text
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontSmall
                        font.weight: varChip.selected ? Font.Bold : Font.Medium
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                    }
                }
            }
        }
    }

    // Interactive Keyboard Test Box + Effective Mapping Summary
    LeosCard {
        Layout.fillWidth: true
        title: "Test Keyboard Input"
        subtitle: "Use this scratchpad to verify punctuation, symbols, and layout keys."

        LeosTextField {
            id: keyboardTestField
            Layout.fillWidth: true
            placeholderText: "Type here to test keys (e.g. @ # $ % & / - _ ? !)"
        }

        Rectangle {
            Layout.fillWidth: true
            radius: Theme.radiusBanner
            color: Theme.surfaceAlt
            border.width: 1
            border.color: Theme.border
            implicitHeight: effectiveFlow.implicitHeight + 24

            Flow {
                id: effectiveFlow
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                anchors.margins: 12
                spacing: 10

                LeosBadge {
                    text: "Console KEYMAP=" + installerController.keyboardLayout
                    variant: "teal"
                    monospace: true
                }
                LeosBadge {
                    text: "Hyprland kb_layout=" + installerController.keyboardLayout
                    variant: "accent"
                    monospace: true
                }
                LeosBadge {
                    text: "kb_variant=" + (installerController.keyboardVariant.length > 0
                                               ? installerController.keyboardVariant
                                               : "(default)")
                    variant: "muted"
                    monospace: true
                }
            }
        }
    }
}
