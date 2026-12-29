import QtQuick
import QtQuick.Controls

Button {
    id: control

    property string variant: "secondary" // "primary" | "secondary" | "danger" | "ghost"
    property bool compact: false

    hoverEnabled: true
    activeFocusOnTab: true
    leftPadding: compact ? 12 : 18
    rightPadding: compact ? 12 : 18
    topPadding: compact ? 7 : 10
    bottomPadding: compact ? 7 : 10

    implicitWidth: Math.max(compact ? 64 : 96, contentItem.implicitWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(compact ? 32 : 40, contentItem.implicitHeight + topPadding + bottomPadding)

    font.family: Theme.fontFamily
    font.pixelSize: compact ? Theme.fontSmall : Theme.fontBody
    font.weight: variant === "primary" || variant === "danger" ? Font.Bold : Font.DemiBold

    contentItem: Text {
        text: control.text
        font: control.font
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
        color: {
            if (!control.enabled) {
                return Theme.textMuted
            }
            if (control.variant === "primary") {
                return Theme.accentText
            }
            if (control.variant === "danger") {
                return Theme.dangerText
            }
            return Theme.text
        }
    }

    background: Rectangle {
        radius: Theme.radiusButton
        color: {
            if (!control.enabled) {
                return Theme.surfaceHigh
            }
            if (control.variant === "primary") {
                if (control.down) return Theme.accentPressed
                if (control.hovered) return Theme.accentHover
                return Theme.accent
            }
            if (control.variant === "danger") {
                if (control.down) return Theme.danger
                if (control.hovered) return Theme.dangerHover
                return Theme.danger
            }
            if (control.variant === "ghost") {
                if (control.down) return Theme.surfaceHigh
                if (control.hovered) return Theme.surfaceAlt
                return "transparent"
            }
            if (control.down) return Theme.surfaceHigh
            if (control.hovered) return Theme.surfaceHigh
            return Theme.surfaceAlt
        }
        border.width: control.activeFocus ? 2 : (control.variant === "ghost" ? 0 : 1)
        border.color: {
            if (control.activeFocus) {
                return Theme.accent
            }
            if (!control.enabled) {
                return Theme.border
            }
            if (control.variant === "primary") {
                return Theme.accent
            }
            if (control.variant === "danger") {
                return Theme.danger
            }
            return Theme.border
        }
        opacity: control.enabled ? 1.0 : 0.55
    }
}
