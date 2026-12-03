import QtQuick 2.6
import Sailfish.Silica 1.0

// Настройки хранения: что уже скачано для языков и что можно удалить.
// Категории сворачиваются/разворачиваются — как в настройках harbour-opencode.
// Общие наборы harbour-opencode показываются, но удалить их нельзя.
Page {
    id: page

    property var sets: []
    property var speechSets: []
    property var voiceSets: []
    property var translationSets: []
    // Набор, ожидающий удаления после отсчёта RemorsePopup.
    property string pendingId: ""

    function reload() {
        page.sets = []
        if (typeof bridge === "undefined") {
            page.speechSets = []
            page.voiceSets = []
            page.translationSets = []
            return
        }

        try {
            page.sets = JSON.parse(bridge.model_sets())
        } catch (e) {
            console.log("SettingsPage: bad model sets JSON: " + e)
            page.sets = []
        }

        var speech = []
        var voice = []
        var translation = []
        for (var i = 0; i < page.sets.length; i++) {
            var item = page.sets[i]
            if (item.kind === "speech")
                speech.push(item)
            else if (item.kind === "voice")
                voice.push(item)
            else
                translation.push(item)
        }
        page.speechSets = speech
        page.voiceSets = voice
        page.translationSets = translation
    }

    function sizeText(bytes) {
        if (bytes >= 1000000000)
            return (bytes / 1000000000).toFixed(2) + " " + qsTr("GB")
        return Math.max(1, Math.round(bytes / 1000000)) + " " + qsTr("MB")
    }

    function kindText(item) {
        if (item.kind === "speech")
            return qsTr("Speech recognition")
        if (item.kind === "voice")
            return qsTr("Voice")
        return qsTr("Translation")
    }

    function detailText(item) {
        var parts = [page.kindText(item)]
        if (item.kind === "voice")
            parts.push(item.from_name)
        else if (item.kind === "translation")
            parts.push(item.from_name + " → " + item.to_name)
        else
            parts.push(qsTr("all languages"))
        parts.push(page.sizeText(item.size))
        if (item.shared)
            parts.push(qsTr("shared, read-only"))
        else if (!item.complete)
            parts.push(qsTr("incomplete"))
        return parts.join(" · ")
    }

    function queueDelete(id) {
        if (page.pendingId !== "" || deleteRemorse.active)
            return
        if (typeof bridge !== "undefined" && bridge.dl_busy)
            return
        page.pendingId = id
        deleteRemorse.execute(qsTr("Deleted set"), undefined, 6000)
    }

    function commitDelete() {
        var id = page.pendingId
        page.pendingId = ""
        if (id !== "" && typeof bridge !== "undefined")
            bridge.delete_model(id)
        page.reload()
    }

    // Одна строка набора; используется во всех трёх категориях.
    Component {
        id: setRow

        ListItem {
            width: parent ? parent.width : page.width
            contentHeight: Math.max(infoColumn.height, actionArea.height)
                           + 2 * Theme.paddingMedium
            hidden: modelData.id === page.pendingId && deleteRemorse.active

            Column {
                id: infoColumn
                anchors {
                    left: parent.left
                    right: actionArea.left
                    top: parent.top
                    leftMargin: Theme.horizontalPageMargin
                    rightMargin: Theme.paddingMedium
                    topMargin: Theme.paddingMedium
                }
                spacing: Theme.paddingSmall

                Label {
                    width: parent.width
                    truncationMode: TruncationMode.Fade
                    text: modelData.title
                }

                Label {
                    width: parent.width
                    wrapMode: Text.Wrap
                    font.pixelSize: Theme.fontSizeSmall
                    color: Theme.secondaryColor
                    text: page.detailText(modelData)
                }
            }

            Row {
                id: actionArea
                anchors {
                    right: parent.right
                    rightMargin: Theme.horizontalPageMargin
                    verticalCenter: parent.verticalCenter
                }
                spacing: Theme.paddingSmall

                Label {
                    anchors.verticalCenter: parent.verticalCenter
                    visible: modelData.shared
                    text: qsTr("Shared")
                    color: Theme.secondaryColor
                    font.pixelSize: Theme.fontSizeExtraSmall
                }

                IconButton {
                    visible: modelData.owned
                    enabled: !deleteRemorse.active
                             && (typeof bridge === "undefined" || !bridge.dl_busy)
                    icon.source: "image://theme/icon-m-delete"
                    onClicked: page.queueDelete(modelData.id)
                }
            }
        }
    }

    RemorsePopup {
        id: deleteRemorse
        onTriggered: page.commitDelete()
        onCanceled: page.pendingId = ""
    }

    Component.onCompleted: page.reload()

    Connections {
        target: (typeof bridge !== "undefined") ? bridge : null
        onNeeds_setup_changed: page.reload()
    }

    SilicaFlickable {
        id: flick
        anchors.fill: parent
        contentHeight: column.height + Theme.paddingLarge

        Column {
            id: column
            width: parent.width

            PageHeader { title: qsTr("Settings") }

            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                wrapMode: Text.Wrap
                color: Theme.secondaryColor
                font.pixelSize: Theme.fontSizeSmall
                text: qsTr("Downloaded sets take space on the device. Delete only what you no longer need — the app downloads it again when it is required.")
            }

            // Все категории закрыты при открытии страницы; открываем только
            // ту, которая нужна пользователю. currentIndex: -1 — все свернуты.
            ExpandingSectionGroup {
                id: groups
                width: parent.width
                currentIndex: -1

                ExpandingSection {
                    title: qsTr("Speech recognition")
                    content.sourceComponent: Component {
                        Column {
                            width: parent ? parent.width : Screen.width

                            Repeater {
                                model: page.speechSets
                                delegate: setRow
                            }

                            Label {
                                visible: page.speechSets.length === 0
                                x: Theme.horizontalPageMargin
                                width: parent.width - 2 * Theme.horizontalPageMargin
                                color: Theme.secondaryColor
                                font.pixelSize: Theme.fontSizeSmall
                                text: qsTr("Nothing downloaded yet")
                            }
                        }
                    }
                }

                ExpandingSection {
                    title: qsTr("Voice")
                    content.sourceComponent: Component {
                        Column {
                            width: parent ? parent.width : Screen.width

                            Repeater {
                                model: page.voiceSets
                                delegate: setRow
                            }

                            Label {
                                visible: page.voiceSets.length === 0
                                x: Theme.horizontalPageMargin
                                width: parent.width - 2 * Theme.horizontalPageMargin
                                color: Theme.secondaryColor
                                font.pixelSize: Theme.fontSizeSmall
                                text: qsTr("Nothing downloaded yet")
                            }
                        }
                    }
                }

                ExpandingSection {
                    title: qsTr("Translation")
                    content.sourceComponent: Component {
                        Column {
                            width: parent ? parent.width : Screen.width

                            Repeater {
                                model: page.translationSets
                                delegate: setRow
                            }

                            Label {
                                visible: page.translationSets.length === 0
                                x: Theme.horizontalPageMargin
                                width: parent.width - 2 * Theme.horizontalPageMargin
                                color: Theme.secondaryColor
                                font.pixelSize: Theme.fontSizeSmall
                                text: qsTr("Nothing downloaded yet")
                            }
                        }
                    }
                }

                ExpandingSection {
                    title: qsTr("About")
                    content.sourceComponent: Component {
                        Column {
                            width: parent ? parent.width : Screen.width
                            spacing: Theme.paddingSmall

                            Label {
                                x: Theme.horizontalPageMargin
                                width: parent.width - 2 * Theme.horizontalPageMargin
                                color: Theme.secondaryColor
                                text: qsTr("Version %1").arg(
                                          (typeof bridge !== "undefined"
                                           && bridge.version !== "")
                                          ? bridge.version : qsTr("unknown"))
                            }

                            Label {
                                x: Theme.horizontalPageMargin
                                width: parent.width - 2 * Theme.horizontalPageMargin
                                wrapMode: Text.Wrap
                                color: Theme.secondaryColor
                                font.pixelSize: Theme.fontSizeExtraSmall
                                text: qsTr("Sets marked “shared” belong to another app and are never deleted here. Uninstalling the app removes only its own sets, cache and history.")
                            }
                        }
                    }
                }
            }
        }
    }
}
