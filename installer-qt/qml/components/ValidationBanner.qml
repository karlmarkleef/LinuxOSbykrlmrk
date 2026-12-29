import QtQuick
import QtQuick.Layouts

Rectangle {
    id: banner

    property string title: ""
    property string text: ""
    property string variant: "danger" // "danger" | "warning" | "info" | "success"

    readonly property color bgColor: {
        switch (variant) {
        case "warning":
            return Theme.warningBg
        case "info":
            return Theme.tealBg
        case "success":
            return Theme.successBg
        default:
            return Theme.dangerBg
        }
    }

    readonly property color strokeColor: {
        switch (variant) {
        case "warning":
            return Theme.warningBorder
        case "info":
            return Theme.tealBorder
        case "success":
            return Theme.successBorder
        default:
            return Theme.dangerBorder
        }
    }

    readonly property color accentColor: {
        switch (variant) {
        case "warning":
            return Theme.warning
        case "info":
            return Theme.teal
        case "success":
            return Theme.success
        default:
            return Theme.danger
        }
    }

    visible: text.length > 0
    radius: Theme.radiusBanner
    color: bgColor
    border.width: 1
    border.color: strokeColor
    implicitHeight: contentRow.implicitHeight + 24

    RowLayout {
        id: contentRow
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        anchors.leftMargin: 14
        anchors.rightMargin: 14
        spacing: 12

        Rectangle {
            Layout.preferredWidth: 4
            Layout.fillHeight: true
            Layout.minimumHeight: 20
            radius: 2
            color: banner.accentColor
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2

            Text {
                visible: banner.title.length > 0
                Layout.fillWidth: true
                text: banner.title
                color: banner.accentColor
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontSmall
                font.weight: Font.Bold
                wrapMode: Text.WordWrap
            }

            Text {
                Layout.fillWidth: true
                text: banner.text
                color: Theme.text
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontSmall
                wrapMode: Text.WordWrap
            }
        }
    }
}
