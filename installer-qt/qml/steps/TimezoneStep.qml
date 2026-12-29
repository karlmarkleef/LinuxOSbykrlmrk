import QtQuick
import QtQuick.Layouts
import QtQuick.Controls

ColumnLayout {
    id: timezoneStep
    spacing: Theme.space4

    StepHeader {
        Layout.fillWidth: true
        kicker: "Step 3 of 7"
        title: "Timezone"
        subtitle: "Select your IANA timezone. System clocks, journald timestamps, and /etc/localtime will be configured accordingly."
    }

    ValidationBanner {
        Layout.fillWidth: true
        title: "Invalid Timezone"
        text: installerController.timezoneValidationError
        variant: "danger"
    }

    // Selected Timezone Status Card
    Rectangle {
        Layout.fillWidth: true
        radius: Theme.radiusCard
        color: Theme.surface
        border.width: 1
        border.color: installerController.timezoneValid ? Theme.accentBorder : Theme.dangerBorder
        implicitHeight: selectedTzRow.implicitHeight + 36

        RowLayout {
            id: selectedTzRow
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            anchors.leftMargin: 20
            anchors.rightMargin: 20
            spacing: 16

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 4

                Text {
                    text: "SELECTED TIMEZONE"
                    color: Theme.textMuted
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontCaption
                    font.weight: Font.Bold
                    font.letterSpacing: 1.0
                }

                Text {
                    Layout.fillWidth: true
                    text: installerController.timezone
                    color: Theme.text
                    font.family: Theme.monoFontFamily
                    font.pixelSize: Theme.fontH2
                    font.weight: Font.Bold
                    elide: Text.ElideRight
                }

                RowLayout {
                    spacing: 10

                    Text {
                        text: "Local time: " + installerController.timezoneLocalTime
                        color: Theme.teal
                        font.family: Theme.monoFontFamily
                        font.pixelSize: Theme.fontBody
                        font.weight: Font.DemiBold
                    }
                }
            }

            ColumnLayout {
                Layout.alignment: Qt.AlignRight | Qt.AlignVCenter
                spacing: 8

                LeosBadge {
                    Layout.alignment: Qt.AlignRight
                    text: installerController.timezoneValid ? "Valid IANA Zone" : "Invalid Zone"
                    variant: installerController.timezoneValid ? "success" : "danger"
                }

                LeosBadge {
                    Layout.alignment: Qt.AlignRight
                    text: installerController.timezoneOffset
                    variant: installerController.timezoneValid ? "accent" : "danger"
                    monospace: true
                }
            }
        }
    }

    // Quick-Select Chips
    LeosCard {
        Layout.fillWidth: true
        title: "Quick Select"

        Flow {
            Layout.fillWidth: true
            spacing: 8

            Repeater {
                model: installerController.quickTimezones

                delegate: AbstractButton {
                    id: quickChip
                    required property var modelData
                    required property int index

                    readonly property bool selected: installerController.timezone === modelData

                    hoverEnabled: true
                    activeFocusOnTab: true
                    leftPadding: 12
                    rightPadding: 12
                    topPadding: 0
                    bottomPadding: 0
                    implicitWidth: chipText.implicitWidth + 24
                    implicitHeight: 34
                    onClicked: installerController.timezone = modelData

                    background: Rectangle {
                        radius: Theme.radiusPill
                        color: quickChip.selected
                                   ? Theme.accentBg
                                   : (quickChip.hovered ? Theme.surfaceHigh : Theme.surfaceAlt)
                        border.width: quickChip.activeFocus ? 2 : 1
                        border.color: quickChip.activeFocus || quickChip.selected
                                          ? Theme.accent
                                          : Theme.border
                    }

                    contentItem: Text {
                        id: chipText
                        text: modelData
                        color: quickChip.selected ? Theme.accent : Theme.text
                        font.family: Theme.monoFontFamily
                        font.pixelSize: Theme.fontSmall
                        font.weight: quickChip.selected ? Font.Bold : Font.Medium
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                    }
                }
            }
        }
    }

    // Searchable Full IANA Catalog
    LeosCard {
        Layout.fillWidth: true
        title: "All IANA Timezones"
        subtitle: "Showing " + installerController.filteredTimezones.length + " of " + installerController.totalTimezoneCount + " verified zones."

        LeosTextField {
            id: tzSearchField
            Layout.fillWidth: true
            placeholderText: "Search city, region, country, or code (e.g. Ho Chi Minh, Vietnam, VN, Tokyo, UTC)..."
            text: installerController.timezoneSearchQuery
            onTextEdited: {
                if (installerController.timezoneSearchQuery !== text) {
                    installerController.timezoneSearchQuery = text
                }
            }
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 260
            radius: Theme.radiusBanner
            color: Theme.surfaceAlt
            border.width: 1
            border.color: Theme.border
            clip: true

            ListView {
                id: tzListView
                anchors.fill: parent
                anchors.margins: 6
                spacing: 4
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                model: installerController.filteredTimezones
                ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

                delegate: AbstractButton {
                    id: tzRow
                    required property var modelData
                    required property int index

                    readonly property bool selected: installerController.timezone === modelData.id
                    readonly property string metaText: {
                        var parts = []
                        if (modelData.countryNames && modelData.countryNames.length > 0) {
                            parts.push(modelData.countryNames)
                        }
                        if (modelData.comment && modelData.comment.length > 0) {
                            parts.push(modelData.comment)
                        }
                        return parts.join(" \u2022 ")
                    }

                    width: ListView.view ? (ListView.view.width - 12) : 200
                    height: 48
                    leftPadding: 12
                    rightPadding: 12
                    topPadding: 0
                    bottomPadding: 0
                    hoverEnabled: true
                    activeFocusOnTab: true
                    onClicked: installerController.timezone = modelData.id

                    background: Rectangle {
                        radius: Theme.radiusInput
                        color: tzRow.selected
                                   ? Theme.accentBg
                                   : (tzRow.hovered ? Theme.surfaceHigh : "transparent")
                        border.width: tzRow.activeFocus ? 2 : (tzRow.selected ? 1 : 0)
                        border.color: tzRow.activeFocus
                                          ? Theme.accent
                                          : (tzRow.selected ? Theme.accentBorder : "transparent")
                    }

                    contentItem: RowLayout {
                        spacing: 10

                        Rectangle {
                            Layout.preferredWidth: 18
                            Layout.preferredHeight: 18
                            radius: 9
                            color: tzRow.selected ? Theme.accent : "transparent"
                            border.width: 2
                            border.color: tzRow.selected ? Theme.accent : Theme.border

                            Text {
                                anchors.centerIn: parent
                                visible: tzRow.selected
                                text: "\u2713"
                                color: Theme.accentText
                                font.pixelSize: 11
                                font.weight: Font.Bold
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 1

                            Text {
                                Layout.fillWidth: true
                                text: modelData.id
                                color: Theme.text
                                font.family: Theme.monoFontFamily
                                font.pixelSize: Theme.fontBody
                                font.weight: tzRow.selected ? Font.Bold : Font.Medium
                                elide: Text.ElideRight
                            }

                            Text {
                                visible: tzRow.metaText.length > 0
                                Layout.fillWidth: true
                                text: tzRow.metaText
                                color: Theme.textMuted
                                font.family: Theme.fontFamily
                                font.pixelSize: Theme.fontCaption
                                elide: Text.ElideRight
                            }
                        }

                        LeosBadge {
                            text: modelData.utcOffset
                            variant: tzRow.selected ? "accent" : "muted"
                            monospace: true
                        }
                    }
                }
            }

            Text {
                anchors.centerIn: parent
                visible: installerController.filteredTimezones.length === 0
                text: "No valid timezones match your search."
                color: Theme.textMuted
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontBody
            }
        }
    }
}
