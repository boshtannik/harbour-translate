import QtQuick 2.6
import Sailfish.Silica 1.0

// Пометка для сохранённого диалога: название или любая заметка.
Page {
    id: page

    property string sessionId: ""
    property string initialTitle: ""

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height

        PullDownMenu {
            MenuItem {
                text: qsTr("Save")
                onClicked: page.save()
            }
        }

        Column {
            id: column
            width: parent.width
            spacing: Theme.paddingMedium

            PageHeader { title: qsTr("Conversation note") }

            TextField {
                id: field
                width: parent.width
                label: qsTr("Note")
                placeholderText: qsTr("For example, a trip")
                text: page.initialTitle
                inputMethodHints: Qt.ImhNoPredictiveText
                EnterKey.onClicked: {
                    focus = false
                    page.save()
                }
            }

            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                wrapMode: Text.Wrap
                color: Theme.secondaryColor
                font.pixelSize: Theme.fontSizeExtraSmall
                text: qsTr("Leave the field empty to remove the note.")
            }

            Button {
                anchors.horizontalCenter: parent.horizontalCenter
                text: qsTr("Save")
                onClicked: page.save()
            }
        }
    }

    function save() {
        if (typeof bridge === "undefined")
            return
        bridge.rename_session(page.sessionId, field.text)
        pageStack.pop()
    }
}
