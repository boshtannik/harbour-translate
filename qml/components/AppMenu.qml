import QtQuick 2.6
import Sailfish.Silica 1.0

// Общее меню приложения: History, Text translation, Settings и New chat.
PullDownMenu {
    property bool showHistory: true
    property bool showNewChat: true

    MenuItem {
        visible: showHistory
        text: qsTr("History")
        onClicked: app.openHistory()
    }

    MenuItem {
        text: qsTr("Text translation")
        onClicked: app.openTextTranslate()
    }

    MenuItem {
        text: qsTr("Settings")
        onClicked: app.openSettings()
    }

    MenuItem {
        visible: showNewChat
        text: qsTr("New chat")
        onClicked: app.openNewChat()
    }
}
