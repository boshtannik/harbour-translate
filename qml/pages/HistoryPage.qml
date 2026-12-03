import QtQuick 2.6
import Sailfish.Silica 1.0
import "../components"

// Список сохранённых диалогов. Каждая сессия помнит свою пару языков.
Page {
    id: page

    property var sessions: []
    // Идентификаторы диалогов, ожидающих удаления. Один общий remorse на
    // странице: таймер не живёт в делегате, поэтому пересборка списка не
    // сбрасывает чужие отсчёты, а несколько удалений идут одной операцией.
    property var pendingIds: []

    function commitDeletes() {
        var ids = page.pendingIds.slice()
        page.pendingIds = []
        if (typeof bridge !== "undefined" && ids.length > 0)
            bridge.delete_sessions(JSON.stringify(ids))
    }

    function queueDelete(id) {
        if (page.pendingIds.indexOf(id) >= 0 || clearRemorse.active)
            return
        page.pendingIds.push(id)
        page.pendingIds = page.pendingIds.slice()
        if (!deleteRemorse.active)
            deleteRemorse.execute(qsTr("Deleted conversations"))
    }

    RemorsePopup {
        id: deleteRemorse
        onTriggered: page.commitDeletes()
        onCanceled: page.pendingIds = []
    }

    // «Удалить всё» стоит первым пунктом меню (до него труднее дотянуться) и
    // даёт 8 секунд на отмену: историю нельзя восстановить после очистки.
    function queueClearAll() {
        if (page.sessions.length === 0 || clearRemorse.active || deleteRemorse.active)
            return
        clearRemorse.execute(qsTr("Deleted all conversations"), undefined, 8000)
    }

    function commitClearAll() {
        if (typeof bridge !== "undefined")
            bridge.clear_history()
    }

    RemorsePopup {
        id: clearRemorse
        onTriggered: page.commitClearAll()
    }

    function reload() {
        if (typeof bridge === "undefined")
            return []
        try {
            return JSON.parse(bridge.history)
        } catch (e) {
            console.log("HistoryPage: bad history JSON: " + e)
            return []
        }
    }

    Component.onCompleted: page.sessions = reload()

    Connections {
        target: (typeof bridge !== "undefined") ? bridge : null
        onHistory_changed: page.sessions = reload()
    }

    // Пара `a ↔ b` не говорит, кто говорил. Показываем направление последней
    // фразы; для пустого диалога — саму пару.
    function pairTitle(item) {
        if (item.speaker_lang && item.target_lang
                && item.speaker_lang !== item.target_lang) {
            return app.languageName(item.speaker_lang) + " → "
                   + app.languageName(item.target_lang)
        }
        return app.languageName(item.lang_a) + " ↔ " + app.languageName(item.lang_b)
    }

    function when(ts) {
        var d = new Date(ts * 1000)
        if (isNaN(d.getTime()))
            return ""
        return d.toLocaleDateString() + " " + d.toLocaleTimeString(Qt.locale(), "hh:mm")
    }

    SilicaListView {
        id: list
        anchors.fill: parent
        model: page.sessions
        header: PageHeader { title: qsTr("History") }

        PullDownMenu {
            // Самый первый пункт: очистка истории с отменой по таймеру.
            MenuItem {
                text: qsTr("Delete all")
                enabled: page.sessions.length > 0 && !deleteRemorse.active
                onClicked: page.queueClearAll()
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
                text: qsTr("New chat")
                onClicked: app.openNewChat(true)
            }
        }

        delegate: ListItem {
            id: item
            width: list.width

            // Пока идёт отсчёт, строка спрятана, но остаётся в модели:
            // остальные делегаты и их меню не пересоздаются.
            hidden: page.pendingIds.indexOf(modelData.id) >= 0
            // Три строки не помещаются в itemSizeLarge: без этого они
            // заезжают на соседние элементы списка.
            contentHeight: infoColumn.height + 2 * Theme.paddingMedium

            onClicked: app.openHistoryChat(modelData.id)

            // Компонент, а не готовый ContextMenu: Silica создаёт меню только
            // на время показа и корректно снимает затемнение после закрытия.
            menu: Component {
                ContextMenu {
                    MenuItem {
                        text: qsTr("Rename / note")
                        onClicked: app.openRename(modelData.id, modelData.title || "")
                    }
                    MenuItem {
                        text: qsTr("Delete")
                        onClicked: page.queueDelete(modelData.id)
                    }
                }
            }

            Column {
                id: infoColumn
                anchors {
                    left: parent.left
                    right: parent.right
                    top: parent.top
                    leftMargin: Theme.horizontalPageMargin
                    rightMargin: Theme.horizontalPageMargin
                    topMargin: Theme.paddingMedium
                }
                spacing: Theme.paddingSmall

                Label {
                    width: parent.width
                    truncationMode: TruncationMode.Fade
                    color: item.highlighted ? Theme.highlightColor : Theme.primaryColor
                    text: (modelData.title && modelData.title !== "")
                          ? modelData.title : page.pairTitle(modelData)
                }

                Label {
                    width: parent.width
                    truncationMode: TruncationMode.Fade
                    font.pixelSize: Theme.fontSizeSmall
                    color: item.highlighted ? Theme.secondaryHighlightColor : Theme.secondaryColor
                    text: modelData.preview !== "" ? modelData.preview : qsTr("Empty conversation")
                }

                Label {
                    width: parent.width
                    font.pixelSize: Theme.fontSizeExtraSmall
                    color: Theme.secondaryColor
                    text: ((modelData.title && modelData.title !== "")
                           ? page.pairTitle(modelData) + " · " : "")
                          + page.when(modelData.created_at)
                          + (modelData.message_count > 0 ? " · " + modelData.message_count : "")
                }
            }
        }

        ViewPlaceholder {
            enabled: page.sessions.length === 0
            text: qsTr("No saved conversations")
            hintText: qsTr("Hold a language button on the main screen to start one")
        }
    }
}
