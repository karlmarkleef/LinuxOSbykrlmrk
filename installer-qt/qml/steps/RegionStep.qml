import QtQuick
import QtQuick.Layouts
import QtQuick.Controls

ColumnLayout {
    id: regionStep
    spacing: Theme.space4

    StepHeader {
        Layout.fillWidth: true
        kicker: "Step 2 of 7"
        title: "Language & Region"
        subtitle: "Choose the system display language, regional number/date formatting locale, and preferred date & time style."
    }

    ValidationBanner {
        Layout.fillWidth: true
        title: "Invalid Regional Configuration"
        text: installerController.regionValidationError
        variant: "danger"
    }

    // System Language / Locale Selector
    LeosCard {
        Layout.fillWidth: true
        title: "System Language (LANG)"
        subtitle: "Selected: " + installerController.locale

        LeosTextField {
            id: localeSearchField
            Layout.fillWidth: true
            placeholderText: "Search language or locale (e.g. English, Vietnamese, vi_VN, de_DE, ja_JP)..."
            text: installerController.localeSearchQuery
            onTextEdited: {
                if (installerController.localeSearchQuery !== text) {
                    installerController.localeSearchQuery = text
                }
            }
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 216
            radius: Theme.radiusBanner
            color: Theme.surfaceAlt
            border.width: 1
            border.color: Theme.border
            clip: true

            ListView {
                id: localeListView
                anchors.fill: parent
                anchors.margins: 6
                spacing: 4
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                model: installerController.filteredLocales
                ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

                delegate: AbstractButton {
                    id: localeRow
                    required property var modelData
                    required property int index

                    readonly property bool selected: installerController.locale === modelData.id

                    width: ListView.view ? (ListView.view.width - 12) : 200
                    height: 44
                    leftPadding: 12
                    rightPadding: 12
                    topPadding: 0
                    bottomPadding: 0
                    hoverEnabled: true
                    activeFocusOnTab: true
                    onClicked: installerController.locale = modelData.id

                    background: Rectangle {
                        radius: Theme.radiusInput
                        color: localeRow.selected
                                   ? Theme.accentBg
                                   : (localeRow.hovered ? Theme.surfaceHigh : "transparent")
                        border.width: localeRow.activeFocus ? 2 : (localeRow.selected ? 1 : 0)
                        border.color: localeRow.activeFocus
                                          ? Theme.accent
                                          : (localeRow.selected ? Theme.accentBorder : "transparent")
                    }

                    contentItem: RowLayout {
                        spacing: 10

                        Rectangle {
                            Layout.preferredWidth: 18
                            Layout.preferredHeight: 18
                            radius: 9
                            color: localeRow.selected ? Theme.accent : "transparent"
                            border.width: 2
                            border.color: localeRow.selected ? Theme.accent : Theme.border

                            Text {
                                anchors.centerIn: parent
                                visible: localeRow.selected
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
                                text: modelData.name
                                color: Theme.text
                                font.family: Theme.fontFamily
                                font.pixelSize: Theme.fontBody
                                font.weight: localeRow.selected ? Font.Bold : Font.Medium
                                elide: Text.ElideRight
                            }

                            Text {
                                visible: modelData.nativeName !== modelData.name
                                Layout.fillWidth: true
                                text: modelData.nativeName
                                color: Theme.textMuted
                                font.family: Theme.fontFamily
                                font.pixelSize: Theme.fontCaption
                                elide: Text.ElideRight
                            }
                        }

                        LeosBadge {
                            text: modelData.id
                            variant: localeRow.selected ? "accent" : "muted"
                            monospace: true
                        }
                    }
                }
            }

            Text {
                anchors.centerIn: parent
                visible: installerController.filteredLocales.length === 0
                text: "No UTF-8 locales match your search."
                color: Theme.textMuted
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontBody
            }
        }
    }

    // Region / Format Locale Selector
    LeosCard {
        Layout.fillWidth: true
        title: "Region & Format Locale"
        subtitle: "Drives LC_TIME, LC_NUMERIC, LC_MONETARY, and LC_MEASUREMENT (active: " + installerController.region + ")."

        Flow {
            Layout.fillWidth: true
            spacing: 8

            AbstractButton {
                id: matchLangChip
                readonly property bool selected: installerController.regionMatchesLanguage
                hoverEnabled: true
                activeFocusOnTab: true
                leftPadding: 12
                rightPadding: 12
                topPadding: 0
                bottomPadding: 0
                implicitWidth: matchLangLabel.implicitWidth + 24
                implicitHeight: 34
                onClicked: installerController.regionMatchesLanguage = true

                background: Rectangle {
                    radius: Theme.radiusPill
                    color: matchLangChip.selected
                               ? Theme.accentBg
                               : (matchLangChip.hovered ? Theme.surfaceHigh : Theme.surfaceAlt)
                    border.width: matchLangChip.activeFocus ? 2 : 1
                    border.color: matchLangChip.activeFocus || matchLangChip.selected
                                      ? Theme.accent
                                      : Theme.border
                }

                contentItem: Text {
                    id: matchLangLabel
                    text: "Match language (" + installerController.locale + ")"
                    color: matchLangChip.selected ? Theme.accent : Theme.text
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontSmall
                    font.weight: matchLangChip.selected ? Font.Bold : Font.Medium
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                }
            }

            Repeater {
                model: installerController.regionChoices

                delegate: AbstractButton {
                    id: regionChip
                    required property var modelData
                    required property int index

                    readonly property bool selected: !installerController.regionMatchesLanguage &&
                                                     installerController.region === modelData.id

                    hoverEnabled: true
                    activeFocusOnTab: true
                    leftPadding: 12
                    rightPadding: 12
                    topPadding: 0
                    bottomPadding: 0
                    implicitWidth: regionChipText.implicitWidth + 24
                    implicitHeight: 34
                    onClicked: {
                        installerController.regionMatchesLanguage = false
                        installerController.region = modelData.id
                    }

                    background: Rectangle {
                        radius: Theme.radiusPill
                        color: regionChip.selected
                                   ? Theme.accentBg
                                   : (regionChip.hovered ? Theme.surfaceHigh : Theme.surfaceAlt)
                        border.width: regionChip.activeFocus ? 2 : 1
                        border.color: regionChip.activeFocus || regionChip.selected
                                          ? Theme.accent
                                          : Theme.border
                    }

                    contentItem: Text {
                        id: regionChipText
                        text: modelData.id
                        color: regionChip.selected ? Theme.accent : Theme.text
                        font.family: Theme.monoFontFamily
                        font.pixelSize: Theme.fontSmall
                        font.weight: regionChip.selected ? Font.Bold : Font.Medium
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                    }
                }
            }
        }
    }

    // Date & Time Format Cards
    LeosCard {
        Layout.fillWidth: true
        title: "Date & Time Format"
        subtitle: "Live preview computed from current system time."

        RowLayout {
            Layout.fillWidth: true
            spacing: 12

            Repeater {
                model: installerController.dateFormats

                delegate: AbstractButton {
                    id: fmtCard
                    required property var modelData
                    required property int index

                    readonly property bool selected: installerController.dateFormat === modelData.id
                    readonly property string livePreview: {
                        var tick = installerController.clockTick
                        var tz = installerController.timezone
                        return (tick >= 0 && tz.length >= 0)
                                   ? installerController.formatDatePreview(modelData.id)
                                   : ""
                    }

                    Layout.fillWidth: true
                    padding: 14
                    implicitHeight: fmtCol.implicitHeight + 28
                    hoverEnabled: true
                    activeFocusOnTab: true
                    onClicked: installerController.dateFormat = modelData.id

                    background: Rectangle {
                        radius: Theme.radiusBanner
                        color: fmtCard.selected
                                   ? Theme.accentBg
                                   : (fmtCard.hovered ? Theme.surfaceHigh : Theme.surfaceAlt)
                        border.width: fmtCard.activeFocus ? 2 : (fmtCard.selected ? 2 : 1)
                        border.color: fmtCard.activeFocus || fmtCard.selected
                                          ? Theme.accent
                                          : Theme.border
                    }

                    contentItem: ColumnLayout {
                        id: fmtCol
                        spacing: 6

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8

                            Rectangle {
                                Layout.preferredWidth: 16
                                Layout.preferredHeight: 16
                                radius: 8
                                color: "transparent"
                                border.width: 2
                                border.color: fmtCard.selected ? Theme.accent : Theme.border

                                Rectangle {
                                    anchors.centerIn: parent
                                    visible: fmtCard.selected
                                    width: 8
                                    height: 8
                                    radius: 4
                                    color: Theme.accent
                                }
                            }

                            Text {
                                Layout.fillWidth: true
                                text: modelData.label
                                color: Theme.text
                                font.family: Theme.fontFamily
                                font.pixelSize: Theme.fontSmall
                                font.weight: Font.Bold
                                wrapMode: Text.WordWrap
                            }
                        }

                        Text {
                            Layout.fillWidth: true
                            text: fmtCard.livePreview
                            color: fmtCard.selected ? Theme.accent : Theme.teal
                            font.family: Theme.monoFontFamily
                            font.pixelSize: Theme.fontBody
                            font.weight: Font.Bold
                        }

                        Text {
                            Layout.fillWidth: true
                            text: modelData.id + "  \u2022  " + modelData.description
                            color: Theme.textMuted
                            font.family: Theme.monoFontFamily
                            font.pixelSize: Theme.fontCaption
                            elide: Text.ElideRight
                        }
                    }
                }
            }
        }
    }
}
