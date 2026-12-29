import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: header

    property string kicker: ""
    property string title: ""
    property string subtitle: ""

    spacing: 6

    Text {
        visible: header.kicker.length > 0
        Layout.fillWidth: true
        text: header.kicker.toUpperCase()
        color: Theme.accent
        font.family: Theme.fontFamily
        font.pixelSize: Theme.fontCaption
        font.weight: Font.Bold
        font.letterSpacing: 1.2
    }

    Text {
        Layout.fillWidth: true
        text: header.title
        color: Theme.text
        font.family: Theme.fontFamily
        font.pixelSize: Theme.fontH1
        font.weight: Font.Bold
        wrapMode: Text.WordWrap
    }

    Text {
        visible: header.subtitle.length > 0
        Layout.fillWidth: true
        text: header.subtitle
        color: Theme.textMuted
        font.family: Theme.fontFamily
        font.pixelSize: Theme.fontBody
        wrapMode: Text.WordWrap
    }
}
