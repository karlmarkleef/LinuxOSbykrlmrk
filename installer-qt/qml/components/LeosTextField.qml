import QtQuick
import QtQuick.Controls

TextField {
    id: field

    property bool invalid: false
    property bool monospace: false

    activeFocusOnTab: true
    color: Theme.text
    placeholderTextColor: Theme.textMuted
    selectionColor: Theme.accent
    selectedTextColor: Theme.accentText
    font.family: monospace ? Theme.monoFontFamily : Theme.fontFamily
    font.pixelSize: Theme.fontBody

    leftPadding: 14
    rightPadding: 14
    topPadding: 10
    bottomPadding: 10
    implicitHeight: 42

    background: Rectangle {
        radius: Theme.radiusInput
        color: field.enabled ? Theme.surfaceAlt : Theme.surface
        border.width: field.activeFocus ? 2 : 1
        border.color: {
            if (field.activeFocus) {
                return Theme.accent
            }
            if (field.invalid) {
                return Theme.danger
            }
            return Theme.border
        }
    }
}
