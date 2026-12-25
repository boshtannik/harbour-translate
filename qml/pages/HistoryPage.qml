import QtQuick 2.6
import Sailfish.Silica 1.0
import "../components"

// Список сохранённых диалогов. Каждая сессия помнит свою пару языков.
Page {
    id: page

    property string query: ""
    property var pendingIds: []
    property int totalCount: 0
    property bool reloading: false

    ListModel {
        id: sessionsModel
    }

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
        if (page.totalCount === 0 || clearRemorse.active || deleteRemorse.active)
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

    function loadSessions(updateTotal) {
        if (typeof bridge === "undefined") {
            sessionsModel.clear()
            return
        }
        if (updateTotal) {
            try {
                page.totalCount = JSON.parse(bridge.history).length
            } catch (e) {
                page.totalCount = 0
            }
        }
        var items = []
        try {
            var json = page.query.trim().length > 0
                    ? bridge.search_history(page.query)
                    : bridge.history
            items = JSON.parse(json)
        } catch (e) {
            console.log("HistoryPage: bad history JSON: " + e)
            items = []
        }
        page.reloading = true
        sessionsModel.clear()
        for (var i = 0; i < items.length; i++) {
            var item = items[i]
            sessionsModel.append({
                "sessionId": item.id,
                "created_at": item.created_at,
                "message_count": item.message_count,
                "lang_a": item.lang_a,
                "lang_b": item.lang_b,
                "speaker_lang": item.speaker_lang,
                "target_lang": item.target_lang,
                "preview": item.preview,
                "title": item.title || ""
            })
        }
        page.reloading = false
    }

    function reload() {
        return loadSessions(true)
    }

    Component.onCompleted: page.reload()

    Connections {
        target: (typeof bridge !== "undefined") ? bridge : null
        onHistory_changed: page.reload()
    }

    // Keep the search field focused if the list model update steals focus
    // (otherwise the keyboard closes after the first typed letter).
    Timer {
        id: focusKeeper
        interval: 0
        repeat: false
        onTriggered: {
            if (searchField.text.length > 0 && !searchField.focus)
                searchField.forceActiveFocus()
        }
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
        model: sessionsModel

        header: Column {
            width: list.width

            PageHeader { width: parent.width; title: qsTr("History") }

            SearchField {
                id: searchField
                width: parent.width
                placeholderText: qsTr("Search conversations")
                onTextChanged: {
                    if (page.query === text)
                        return
                    page.query = text
                    page.loadSessions(false)
                    focusKeeper.restart()
                }
            }
        }

        PullDownMenu {
            // Самый первый пункт: очистка истории с отменой по таймеру.
            MenuItem {
                text: qsTr("Delete all")
                enabled: page.totalCount > 0 && !deleteRemorse.active
                onClicked: page.queueClearAll()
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
                text: qsTr("New chat")
                onClicked: app.openNewChat(true)
            }
        }

        delegate: ListItem {
            id: item
            width: list.width

            property string sessionId: model.sessionId
            property string sessionTitle: model.title || ""

            // Пока идёт отсчёт, строка спрятана, но остаётся в модели:
            // остальные делегаты и их меню не пересоздаются.
            hidden: page.pendingIds.indexOf(sessionId) >= 0
            // Три строки не помещаются в itemSizeLarge: без этого они
            // заезжают на соседние элементы списка.
            contentHeight: infoColumn.height + 2 * Theme.paddingMedium

            onClicked: app.openHistoryChat(sessionId)

            // Компонент, а не готовый ContextMenu: Silica создаёт меню только
            // на время показа и корректно снимает затемнение после закрытия.
            menu: Component {
                ContextMenu {
                    MenuItem {
                        text: qsTr("Rename / note")
                        onClicked: app.openRename(item.sessionId, item.sessionTitle)
                    }
                    MenuItem {
                        text: qsTr("Delete")
                        onClicked: page.queueDelete(item.sessionId)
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
                    text: (model.title && model.title !== "")
                          ? model.title : page.pairTitle(model)
                }

                Label {
                    width: parent.width
                    truncationMode: TruncationMode.Fade
                    font.pixelSize: Theme.fontSizeSmall
                    color: item.highlighted ? Theme.secondaryHighlightColor : Theme.secondaryColor
                    text: model.preview !== "" ? model.preview : qsTr("Empty conversation")
                }

                Label {
                    width: parent.width
                    font.pixelSize: Theme.fontSizeExtraSmall
                    color: Theme.secondaryColor
                    text: ((model.title && model.title !== "")
                           ? page.pairTitle(model) + " · " : "")
                          + page.when(model.created_at)
                          + (model.message_count > 0 ? " · " + model.message_count : "")
                }
            }
        }

        ViewPlaceholder {
            enabled: sessionsModel.count === 0
            text: page.query.trim().length > 0 ? qsTr("Nothing found")
                                               : qsTr("No saved conversations")
            hintText: page.query.trim().length > 0
                      ? qsTr("Try another search")
                      : qsTr("Hold a language button on the main screen to start one")
        }
    }
}
