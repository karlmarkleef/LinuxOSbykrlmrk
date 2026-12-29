import QtQuick
import QtQuick.Layouts

Rectangle {
    id: card

    property string title: ""
    property string subtitle: ""
    property int cardPadding: 20
    property color cardColor: Theme.surface
    property color cardBorderColor: Theme.border
    default property alias content: bodyColumn.data

    radius: Theme.radiusCard
    color: cardColor
    border.width: 1
    border.color: cardBorderColor
    implicitHeight: outerLayout.implicitHeight + cardPadding * 2

    ColumnLayout {
        id: outerLayout
        anchors.fill: parent
        anchors.margins: card.cardPadding
        spacing: Theme.space3

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 4
            visible: card.title.length > 0 || card.subtitle.length > 0

            Text {
                visible: card.title.length > 0
                Layout.fillWidth: true
                text: card.title
                color: Theme.text
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontH3
                font.weight: Font.Bold
                wrapMode: Text.WordWrap
            }

            Text {
                visible: card.subtitle.length > 0
                Layout.fillWidth: true
                text: card.subtitle
                color: Theme.textMuted
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontSmall
                wrapMode: Text.WordWrap
            }
        }

        ColumnLayout {
            id: bodyColumn
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: Theme.space3
        }
    }
}
