import QtQuick 2.6
import Sailfish.Silica 1.0

// Общее меню приложения: History и Languages доступны и из чата, и из истории.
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
        text: qsTr("Languages")
        onClicked: app.openLanguages()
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
