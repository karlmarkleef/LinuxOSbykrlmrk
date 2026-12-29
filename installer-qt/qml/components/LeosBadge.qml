import QtQuick

Rectangle {
    id: badge

    property string text: ""
    property string variant: "muted" // "accent" | "teal" | "success" | "warning" | "danger" | "muted"
    property bool monospace: false

    readonly property color fillColor: {
        switch (variant) {
        case "accent":
            return Theme.accentBg
        case "teal":
            return Theme.tealBg
        case "success":
            return Theme.successBg
        case "warning":
            return Theme.warningBg
        case "danger":
            return Theme.dangerBg
        default:
            return Theme.surfaceHigh
        }
    }

    readonly property color strokeColor: {
        switch (variant) {
        case "accent":
            return Theme.accentBorder
        case "teal":
            return Theme.tealBorder
        case "success":
            return Theme.successBorder
        case "warning":
            return Theme.warningBorder
        case "danger":
            return Theme.dangerBorder
        default:
            return Theme.border
        }
    }

    readonly property color labelColor: {
        switch (variant) {
        case "accent":
            return Theme.accent
        case "teal":
            return Theme.teal
        case "success":
            return Theme.success
        case "warning":
            return Theme.warning
        case "danger":
            return Theme.danger
        default:
            return Theme.textMuted
        }
    }

    radius: Theme.radiusPill
    color: fillColor
    border.width: 1
    border.color: strokeColor
    implicitWidth: labelItem.implicitWidth + 20
    implicitHeight: labelItem.implicitHeight + 10

    Text {
        id: labelItem
        anchors.centerIn: parent
        text: badge.text
        color: badge.labelColor
        font.family: badge.monospace ? Theme.monoFontFamily : Theme.fontFamily
        font.pixelSize: Theme.fontSmall
        font.weight: Font.DemiBold
    }
}
