import QtQuick 2.6
import Sailfish.Silica 1.0
import "../components"

// Старый диалог из History: те же два чата со свайпом, но только для чтения.
Page {
    id: page

    property string sessionId: ""
    property var messages: []
    property string langA: ""
    property string langB: ""
    property string speakerLang: ""
    property string targetLang: ""
    property string title: ""
    property int syncedIndex: -1

    function reload() {
        if (typeof bridge === "undefined")
            return
        var info = []
        try {
            info = JSON.parse(bridge.history)
        } catch (e) {
            console.log("HistoryChatPage: bad history JSON: " + e)
        }
        for (var i = 0; i < info.length; i++) {
            if (info[i].id === page.sessionId) {
                page.langA = info[i].lang_a || ""
                page.langB = info[i].lang_b || ""
                page.speakerLang = info[i].speaker_lang || ""
                page.targetLang = info[i].target_lang || ""
                page.title = info[i].title || ""
                console.log("HistoryChatPage: " + info[i].id + " pair "
                            + page.langA + "/" + page.langB + " last "
                            + page.speakerLang + "->" + page.targetLang)
                break
            }
        }
        try {
            page.messages = JSON.parse(bridge.history_messages(page.sessionId))
        } catch (e) {
            console.log("HistoryChatPage: bad messages JSON: " + e)
            page.messages = []
        }
    }

    Component.onCompleted: page.reload()

    Connections {
        target: (typeof bridge !== "undefined") ? bridge : null
        onHistory_changed: page.reload()
    }

    SilicaFlickable {
        id: historyFlick
        anchors.fill: parent
        contentHeight: height

    PageHeader {
        id: header
        width: parent.width
        title: page.title !== "" ? page.title
               : ((page.speakerLang !== "" && page.targetLang !== ""
                   && page.speakerLang !== page.targetLang)
                  ? app.languageName(page.speakerLang) + " → " + app.languageName(page.targetLang)
                  : app.languageName(page.langA) + " ↔ " + app.languageName(page.langB))
    }

    AppMenu { showNewChat: false }

    ChatSwitcher {
        id: chatSwitcher

        anchors {
            top: header.bottom
            left: parent.left
            right: parent.right
        }
        langA: page.langA
        langB: page.langB
        activeIndex: chats.activeIndex
        onSelected: {
            snapAnimation.to = index * chats.width
            snapAnimation.start()
        }
    }

    Flickable {
        id: chats
        anchors {
            top: chatSwitcher.bottom
            left: parent.left
            right: parent.right
            bottom: parent.bottom
        }
        clip: true
        contentWidth: page.width * 2
        contentHeight: height
        // SFOS Qt 5.6: Flickable.HorizontalFlick.
        flickableDirection: Flickable.HorizontalFlick
        boundsBehavior: Flickable.StopAtBounds

        property int activeIndex: Math.round(contentX / width)

        NumberAnimation on contentX {
            id: snapAnimation
            duration: 220
            easing.type: Easing.InOutQuad
        }

        onMovementEnded: {
            var target = (contentX > width / 2) ? width : 0
            if (contentX !== target)
                snapAnimation.to = target, snapAnimation.start()
        }

        ChatView {
            x: 0
            width: page.width
            height: parent.height
            lang: page.langA
            langA: page.langA
            languageName: app.languageName(lang)
            messageList: splitFor(lang)
            readOnly: true
            externalIndex: page.syncedIndex
            onScrollSynced: page.syncedIndex = index
        }

        ChatView {
            x: page.width
            width: page.width
            height: parent.height
            lang: page.langB
            langA: page.langA
            languageName: app.languageName(lang)
            messageList: splitFor(lang)
            readOnly: true
            externalIndex: page.syncedIndex
            onScrollSynced: page.syncedIndex = index
        }
    }
    }

    function splitFor(lang) {
        var out = []
        for (var i = 0; i < page.messages.length; i++) {
            var m = page.messages[i]
            if (m.speaker_lang === lang || m.target_lang === lang)
                out.push(m)
        }
        return out
    }
}
