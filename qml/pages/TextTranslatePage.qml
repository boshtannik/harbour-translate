import QtQuick 2.6
import Sailfish.Silica 1.0
import "../components"

// Отдельный режим: перевести набранный текст, не записывая его в историю чата.
Page {
    id: page

    property var langs: []
    property int fromIndex: -1
    property int toIndex: -1
    property bool swapping: false
    property bool copied: false
    // Пока заполняем списки, не запускаем авто-замену пары.
    property bool loading: true
    property string fromCode: codeAt(fromIndex)
    property string toCode: codeAt(toIndex)

    function parseLanguages() {
        if (typeof bridge === "undefined")
            return []
        try {
            return JSON.parse(bridge.languages)
        } catch (e) {
            console.log("TextTranslatePage: bad languages JSON: " + e)
            return []
        }
    }

    function indexOfCode(code) {
        for (var i = 0; i < page.langs.length; i++) {
            if (page.langs[i].code === code)
                return i
        }
        return 0
    }

    function codeAt(index) {
        return (index >= 0 && index < page.langs.length) ? page.langs[index].code : ""
    }

    function fromChanged(newIndex) {
        if (page.loading || page.swapping)
            return
        var old = page.fromIndex
        page.fromIndex = newIndex
        if (codeAt(newIndex) !== "" && codeAt(newIndex) === codeAt(page.toIndex)
                && old >= 0 && old !== newIndex) {
            page.swapping = true
            comboTo.currentIndex = old
            page.toIndex = old
            page.swapping = false
        }
    }

    function toChanged(newIndex) {
        if (page.loading || page.swapping)
            return
        var old = page.toIndex
        page.toIndex = newIndex
        if (codeAt(newIndex) !== "" && codeAt(newIndex) === codeAt(page.fromIndex)
                && old >= 0 && old !== newIndex) {
            page.swapping = true
            comboFrom.currentIndex = old
            page.fromIndex = old
            page.swapping = false
        }
    }

    // currentIndex намеренно не привязан к page.fromIndex/toIndex: присваивание
    // в onCurrentIndexChanged разорвало бы binding, и сохранённая пара пропала
    // бы из вида. Применяем индексы сами, когда пункты меню уже созданы.
    function applyIndices() {
        page.loading = true
        comboFrom.currentIndex = page.fromIndex
        comboTo.currentIndex = page.toIndex
        page.loading = false
    }

    function reload() {
        page.langs = parseLanguages()
        fromIndex = indexOfCode((typeof bridge !== "undefined") ? bridge.lang_a : "")
        toIndex = indexOfCode((typeof bridge !== "undefined") ? bridge.lang_b : "")
        applyIndices()
        // Silica может создавать пункты ComboBox лениво — повторяем на тике.
        indexTimer.start()
    }

    Timer {
        id: indexTimer
        interval: 0
        repeat: false
        onTriggered: page.applyIndices()
    }

    Timer {
        id: copiedTimer
        interval: 1500
        repeat: false
        onTriggered: page.copied = false
    }

    // В Qt 5.6 нет QML-типа Clipboard, зато TextEdit умеет copy().
    TextEdit {
        id: copyHelper
        width: 1
        height: 1
        opacity: 0
        function copyText(value) {
            text = value
            selectAll()
            copy()
        }
    }

    function swap() {
        if (typeof bridge === "undefined")
            return
        var a = page.fromIndex
        page.swapping = true
        page.fromIndex = page.toIndex
        page.toIndex = a
        comboFrom.currentIndex = page.fromIndex
        comboTo.currentIndex = page.toIndex
        page.swapping = false
    }

    function translate() {
        if (typeof bridge === "undefined" || fromCode === toCode || fromCode === "")
            return
        page.copied = false
        bridge.translate_text(input.text, fromCode, toCode)
    }

    function clearInput() {
        input.text = ""
        page.copied = false
        if (typeof bridge !== "undefined")
            bridge.clear_text()
    }

    Component.onCompleted: page.reload()

    Connections {
        target: (typeof bridge !== "undefined") ? bridge : null
        onLanguages_changed: page.reload()
    }

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height

        PullDownMenu {
            MenuItem {
                text: qsTr("History")
                onClicked: app.openHistory()
            }
            MenuItem {
                text: qsTr("Settings")
                onClicked: app.openSettings()
            }
            MenuItem {
                text: qsTr("New chat")
                onClicked: app.openNewChat()
            }
        }

        Column {
            id: column
            width: parent.width
            spacing: Theme.paddingMedium

            PageHeader { title: qsTr("Text translation") }

            PreparationPanel {
                id: textPreparation

                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                mode: "text"
                fromLang: page.fromCode
                toLang: page.toCode
                heading: qsTr("Prepare text translation")
                explanation: qsTr("Download the translation components for this language direction. No speech components are needed.")
            }

            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                wrapMode: Text.Wrap
                color: Theme.secondaryColor
                font.pixelSize: Theme.fontSizeSmall
                text: qsTr("Type the text and translate it without a voice recording.")
            }

            Item {
                id: languageRow

                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                height: languageColumn.height

                Column {
                    id: languageColumn

                    width: languageRow.width - swapButton.width - Theme.paddingSmall
                    spacing: Theme.paddingSmall

                    ComboBox {
                        id: comboFrom

                        width: parent.width
                        label: qsTr("From")
                        menu: ContextMenu {
                            Repeater {
                                model: page.langs
                                MenuItem { text: modelData.name }
                            }
                        }
                        onCurrentIndexChanged: page.fromChanged(currentIndex)
                    }

                    ComboBox {
                        id: comboTo

                        width: parent.width
                        label: qsTr("To")
                        menu: ContextMenu {
                            Repeater {
                                model: page.langs
                                MenuItem { text: modelData.name }
                            }
                        }
                        onCurrentIndexChanged: page.toChanged(currentIndex)
                    }
                }

                IconButton {
                    id: swapButton

                    anchors {
                        right: parent.right
                        verticalCenter: parent.verticalCenter
                    }
                    width: Theme.itemSizeMedium
                    height: Theme.itemSizeMedium
                    icon.source: "image://theme/icon-m-transfer"
                    icon.color: Theme.highlightColor
                    onClicked: page.swap()
                }
            }

            TextArea {
                id: input

                width: parent.width
                label: qsTr("Text")
                placeholderText: qsTr("Type text here")
            }

            Row {
                anchors.horizontalCenter: parent.horizontalCenter
                spacing: Theme.paddingLarge

                IconButton {
                    icon.source: "image://theme/icon-m-input-remove"
                    icon.color: enabled ? Theme.highlightColor : Theme.secondaryColor
                    enabled: (input.text.length > 0
                              || ((typeof bridge !== "undefined")
                                  && (bridge.text_result !== "" || bridge.error !== "")))
                             && (typeof bridge === "undefined" || !bridge.text_busy)
                    onClicked: page.clearInput()
                }

                Button {
                    text: qsTr("Translate")
                    enabled: input.text.trim().length > 0
                             && fromCode !== "" && fromCode !== toCode
                             && (typeof bridge !== "undefined")
                             && !bridge.text_busy
                             && !textPreparation.hasMissing
                             && !bridge.dl_busy
                    onClicked: page.translate()
                }
            }

            Item {
                width: parent.width
                height: resultColumn.height + 2 * Theme.paddingMedium

                BusyIndicator {
                    anchors.centerIn: parent
                    size: BusyIndicatorSize.Large
                    running: (typeof bridge !== "undefined") && bridge.text_busy
                    visible: running
                }

                Column {
                    id: resultColumn
                    anchors {
                        left: parent.left
                        right: parent.right
                        top: parent.top
                        leftMargin: Theme.horizontalPageMargin
                        rightMargin: Theme.horizontalPageMargin
                        topMargin: Theme.paddingMedium
                    }
                    spacing: Theme.paddingSmall
                    visible: resultLabel.text !== ""

                    Label {
                        width: parent.width
                        wrapMode: Text.Wrap
                        color: Theme.highlightColor
                        text: qsTr("Translation")
                        font.pixelSize: Theme.fontSizeExtraSmall
                    }

                    Label {
                        id: resultLabel
                        width: parent.width
                        wrapMode: Text.Wrap
                        font.pixelSize: Theme.fontSizeMedium
                        text: (typeof bridge !== "undefined") ? bridge.text_result : ""
                    }

                    Row {
                        spacing: Theme.paddingLarge

                        IconButton {
                            icon.source: app.speaking
                                         ? "image://theme/icon-m-stop"
                                         : "image://theme/icon-m-speaker-on"
                            onClicked: {
                                if (app.speaking) {
                                    app.stopSpeaking()
                                } else {
                                    app.armPlayback()
                                    bridge.speak_text(resultLabel.text, page.toCode)
                                }
                            }
                        }

                        IconButton {
                            icon.source: "image://theme/icon-m-clipboard"
                            enabled: resultLabel.text !== ""
                            onClicked: {
                                copyHelper.copyText(resultLabel.text)
                                page.copied = true
                                copiedTimer.restart()
                            }
                        }
                    }

                    Label {
                        visible: page.copied
                        height: visible ? implicitHeight : 0
                        text: qsTr("Copied")
                        color: Theme.secondaryColor
                        font.pixelSize: Theme.fontSizeExtraSmall
                    }
                }
            }

            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                wrapMode: Text.Wrap
                visible: (typeof bridge !== "undefined") && bridge.error !== ""
                color: "#ff6b6b"
                font.pixelSize: Theme.fontSizeExtraSmall
                text: (typeof bridge !== "undefined") ? bridge.error : ""
            }
        }
    }
}
