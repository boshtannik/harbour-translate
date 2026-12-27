import QtQuick 2.6
import Sailfish.Silica 1.0
import "../components"

// Настройки хранения: что уже скачано для языков и что можно удалить.
// Категории сворачиваются/разворачиваются — как в настройках harbour-opencode.
// Общие наборы harbour-opencode показываются, но удалить их нельзя.
Page {
    id: page

    property var sets: []
    property var speechSets: []
    property var voiceSets: []
    property var translationSets: []
    property var sttOptions: []
    // Набор, ожидающий удаления после отсчёта RemorsePopup.
    property string pendingId: ""

    function reload() {
        page.sets = []
        page.sttOptions = []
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
        try {
            page.sttOptions = JSON.parse(bridge.stt_options())
        } catch (e) {
            console.log("SettingsPage: bad STT options JSON: " + e)
            page.sttOptions = []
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
        if (bytes <= 0)
            return "0 MB"
        if (bytes >= 1000000000)
            return (bytes / 1000000000).toFixed(2) + " " + qsTr("GB")
        return Math.max(1, Math.round(bytes / 1000000)) + " " + qsTr("MB")
    }

    function totalBytes() {
        var total = 0
        for (var i = 0; i < page.sets.length; i++)
            total += Number(page.sets[i].size || 0)
        return total
    }

    function sharedBytes() {
        var total = 0
        for (var i = 0; i < page.sets.length; i++) {
            if (page.sets[i].shared)
                total += Number(page.sets[i].size || 0)
        }
        return total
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

    function sttDetailText(item) {
        var state
        if (item.shared)
            state = qsTr("shared, read-only")
        else if (!item.present)
            state = qsTr("not downloaded")
        else if (!item.complete)
            state = qsTr("incomplete")
        else
            state = qsTr("downloaded")
        return item.size > 0 ? state + " · " + page.sizeText(item.size) : state
    }

    function selectStt(id) {
        if (typeof bridge === "undefined")
            return
        bridge.set_stt_model(id)
        page.reload()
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

    // Строка скачанного набора; используется для голосов и перевода.
    Component {
        id: setRow

        ListItem {
            width: parent ? parent.width : page.width
            contentHeight: infoColumn.height + 2 * Theme.paddingMedium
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

                Label {
                    width: parent.width
                    visible: modelData.needed === true
                    wrapMode: Text.Wrap
                    color: Theme.highlightColor
                    font.pixelSize: Theme.fontSizeExtraSmall
                    text: qsTr("Needed for the current languages")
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

    // Строка выбора движка распознавания речи (включая ещё не скачанные).
    Component {
        id: sttRow

        ListItem {
            id: sttItem

            width: parent ? parent.width : page.width
            contentHeight: infoColumn.height + 2 * Theme.paddingMedium
            hidden: modelData.id === page.pendingId && deleteRemorse.active
            onClicked: {
                if (!modelData.selected && !deleteRemorse.active)
                    page.selectStt(modelData.id)
            }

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
                    color: modelData.selected ? Theme.highlightColor
                                              : (sttItem.highlighted
                                                 ? Theme.highlightColor
                                                 : Theme.primaryColor)
                }

                Label {
                    width: parent.width
                    wrapMode: Text.Wrap
                    font.pixelSize: Theme.fontSizeSmall
                    color: Theme.secondaryColor
                    text: page.sttDetailText(modelData)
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
                    visible: modelData.selected
                    text: qsTr("Selected")
                    color: Theme.highlightColor
                    font.pixelSize: Theme.fontSizeSmall
                }

                IconButton {
                    visible: modelData.present && modelData.owned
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
        onLanguages_changed: page.reload()
        onDl_busy_changed: if (!bridge.dl_busy) page.reload()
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

            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                wrapMode: Text.Wrap
                color: Theme.primaryColor
                font.pixelSize: Theme.fontSizeSmall
                text: qsTr("Storage used: %1").arg(page.sizeText(page.totalBytes()))
                      + (page.sharedBytes() > 0
                         ? " (" + qsTr("shared, read-only: %1").arg(
                               page.sizeText(page.sharedBytes())) + ")" : "")
            }

            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                wrapMode: Text.Wrap
                color: Theme.secondaryColor
                font.pixelSize: Theme.fontSizeSmall
                visible: typeof bridge !== "undefined"
                text: qsTr("Current conversation: %1 ↔ %2").arg(
                          app.languageName(bridge.lang_a)).arg(
                          app.languageName(bridge.lang_b))
            }

            PreparationPanel {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                mode: "voice"
                heading: qsTr("Needed for the current conversation")
                explanation: qsTr("Download these components to use the current language pair offline.")
            }

            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                wrapMode: Text.Wrap
                visible: (typeof bridge !== "undefined") && bridge.error !== ""
                color: "#ff6b6b"
                font.pixelSize: Theme.fontSizeSmall
                text: (typeof bridge !== "undefined") ? bridge.error : ""
            }

            // Все категории закрыты при открытии страницы; открываем только
            // ту, которая нужна пользователю. currentIndex: -1 — все свернуты.
            ExpandingSectionGroup {
                id: groups
                width: parent.width
                currentIndex: -1

                ExpandingSection {
                    title: qsTr("Speech recognition") + " (" + page.sttOptions.length + ")"
                    content.sourceComponent: Component {
                        Column {
                            width: parent ? parent.width : Screen.width

                            Label {
                                x: Theme.horizontalPageMargin
                                width: parent.width - 2 * Theme.horizontalPageMargin
                                wrapMode: Text.Wrap
                                color: Theme.secondaryColor
                                font.pixelSize: Theme.fontSizeExtraSmall
                                text: qsTr("Choose the recognition engine. Smaller models need less space and are faster; larger models recognise speech more accurately. The selected engine downloads when needed.")
                            }

                            Repeater {
                                model: page.sttOptions
                                delegate: sttRow
                            }
                        }
                    }
                }

                ExpandingSection {
                    title: qsTr("Voice") + " (" + page.voiceSets.length + ")"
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
                    title: qsTr("Translation") + " (" + page.translationSets.length + ")"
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
