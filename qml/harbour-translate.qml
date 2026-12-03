import QtQuick 2.6
import QtMultimedia 5.4
import Sailfish.Silica 1.0
import "pages"

ApplicationWindow {
    id: app

    property string stageText: (typeof bridge !== "undefined") ? bridge.stage : "idle"
    property bool speaking: false
    property bool playbackArmed: false

    // Озвучку синтезирует Rust, играет QML.
    MediaPlayer {
        id: ttsPlayer
        onPlaybackStateChanged: {
            if (playbackState === MediaPlayer.StoppedState)
                app.speaking = false
        }
        onError: app.speaking = false
    }

    Connections {
        target: (typeof bridge !== "undefined") ? bridge : null
        onTts_file_changed: {
            if (bridge.tts_file === "")
                return
            // Иконка динамика уже взвела флаг: играем только по явному нажатию.
            // Фоновый worker может прислать tts_file и по другой причине — не играем.
            if (!app.playbackArmed)
                return
            app.playbackArmed = false
            ttsPlayer.source = "file://" + bridge.tts_file
            app.speaking = true
            ttsPlayer.play()
        }
    }

    // Фоновый поток: этапы, готовые фразы, ошибки, подготовка.
    Timer {
        interval: 250
        running: true
        repeat: true
        onTriggered: {
            if (typeof bridge !== "undefined") {
                bridge.poll()
                // Озвучка по иконке: если синтез не удался, сбрасываем взведённый флаг.
                if (bridge.status === "error")
                    app.playbackArmed = false
            }
        }
    }

    function languageName(code) {
        var list = (typeof bridge !== "undefined") ? JSON.parse(bridge.languages) : []
        for (var i = 0; i < list.length; i++) {
            if (list[i].code === code)
                return list[i].name
        }
        return code || ""
    }

    function openHistory() {
        pageStack.push(Qt.resolvedUrl("pages/HistoryPage.qml"))
    }

    function openTextTranslate() {
        pageStack.push(Qt.resolvedUrl("pages/TextTranslatePage.qml"))
    }

    function openHistoryChat(sessionId) {
        pageStack.push(Qt.resolvedUrl("pages/HistoryChatPage.qml"), { sessionId: sessionId })
    }

    function openLanguages() {
        pageStack.push(Qt.resolvedUrl("pages/LanguagePage.qml"))
    }

    function openSettings() {
        pageStack.push(Qt.resolvedUrl("pages/SettingsPage.qml"))
    }

    // Создание чата всегда начинается с выбора языков. Из History после
    // сохранения возвращаемся в чат, а не обратно в список.
    function openNewChat(fromHistory) {
        pageStack.push(Qt.resolvedUrl("pages/LanguagePage.qml"),
                       { newChat: true, fromHistory: fromHistory === true })
    }

    function openRename(sessionId, title) {
        pageStack.push(Qt.resolvedUrl("pages/RenamePage.qml"),
                       { sessionId: sessionId, initialTitle: title || "" })
    }

    function armPlayback() {
        app.playbackArmed = true
    }

    function stopSpeaking() {
        app.playbackArmed = false
        ttsPlayer.stop()
        app.speaking = false
        if (typeof bridge !== "undefined")
            bridge.cancel()
    }

    initialPage: Component { MainPage { } }

    cover: Component {
        CoverBackground {
            Column {
                anchors.centerIn: parent
                width: parent.width - 2 * Theme.paddingLarge
                spacing: Theme.paddingSmall

                Image {
                    anchors.horizontalCenter: parent.horizontalCenter
                    source: "image://theme/icon-m-mic"
                }

                Label {
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                    maximumLineCount: 3
                    elide: Text.ElideRight
                    text: qsTr("Offline translator")
                    font.pixelSize: Theme.fontSizeExtraSmall
                }
            }

            CoverActionList {
                enabled: app.stageText === "idle"
                CoverAction {
                    iconSource: "image://theme/icon-cover-mic"
                    onTriggered: app.activate()
                }
            }
        }
    }
}
