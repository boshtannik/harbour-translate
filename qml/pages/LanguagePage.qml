import QtQuick 2.6
import Sailfish.Silica 1.0
import "../components"

// Выбор пары языков. Список приходит из каталога ядра (bridge.languages),
// поэтому новый язык появляется здесь без правки QML.
Page {
    id: page

    property var langs: []
    property int indexA: -1
    property int indexB: -1
    property string warning: ""
    property bool swapping: false
    // При создании нового чата языки выбираются заново, и даже та же пара
    // должна дать отдельную пустую сессию.
    property bool newChat: false
    property bool fromHistory: false

    function parseLanguages() {
        if (typeof bridge === "undefined")
            return []
        try {
            return JSON.parse(bridge.languages)
        } catch (e) {
            console.log("LanguagePage: bad languages JSON: " + e)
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

    // Одинаковые языки бессмысленны: если выбрали тот же, меняем другую запись.
    // Это убирает ошибку «Choose two different languages» в обычном использовании.
    function comboAChanged(newIndex) {
        if (page.swapping)
            return
        var oldA = page.indexA
        page.indexA = newIndex
        page.warning = ""
        if (codeAt(newIndex) !== "" && codeAt(newIndex) === codeAt(page.indexB)
                && oldA >= 0 && oldA !== newIndex) {
            page.swapping = true
            comboB.currentIndex = oldA
            page.indexB = oldA
            page.swapping = false
        }
    }

    function comboBChanged(newIndex) {
        if (page.swapping)
            return
        var oldB = page.indexB
        page.indexB = newIndex
        page.warning = ""
        if (codeAt(newIndex) !== "" && codeAt(newIndex) === codeAt(page.indexA)
                && oldB >= 0 && oldB !== newIndex) {
            page.swapping = true
            comboA.currentIndex = oldB
            page.indexA = oldB
            page.swapping = false
        }
    }

    Component.onCompleted: {
        page.langs = parseLanguages()
        indexA = indexOfCode((typeof bridge !== "undefined") ? bridge.lang_a : "")
        indexB = indexOfCode((typeof bridge !== "undefined") ? bridge.lang_b : "")
    }

    Connections {
        target: (typeof bridge !== "undefined") ? bridge : null
        onLanguages_changed: {
            page.langs = parseLanguages()
            if (typeof bridge !== "undefined") {
                indexA = indexOfCode(bridge.lang_a)
                indexB = indexOfCode(bridge.lang_b)
            }
        }
    }

    function save() {
        if (page.langs.length < 2 || indexA < 0 || indexB < 0)
            return
        var a = page.langs[indexA].code
        var b = page.langs[indexB].code
        if (a === b) {
            warning = qsTr("Choose two different languages")
            return
        }
        warning = ""
        if (typeof bridge !== "undefined") {
            if (page.newChat)
                bridge.new_chat_with_languages(a, b)
            else
                bridge.set_languages(a, b)
        }
        if (page.newChat && page.fromHistory)
            pageStack.replace(Qt.resolvedUrl("MainPage.qml"))
        else
            pageStack.pop()
    }

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height

        PullDownMenu {
            MenuItem {
                text: page.newChat ? qsTr("Start chat") : qsTr("Save")
                onClicked: page.save()
            }
        }

        Column {
            id: column
            width: parent.width
            spacing: Theme.paddingMedium

            PageHeader {
                title: page.newChat ? qsTr("New chat") : qsTr("Languages")
            }

            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                wrapMode: Text.Wrap
                color: Theme.secondaryColor
                font.pixelSize: Theme.fontSizeSmall
                text: page.newChat
                      ? qsTr("Choose the two languages for the new conversation. Each button speaks its own language.")
                      : qsTr("One phone passes between two people. Each button speaks its own language.")
            }

            SectionHeader { text: qsTr("First person") }

            ComboBox {
                id: comboA
                width: parent.width
                label: qsTr("Language")
                currentIndex: page.indexA
                menu: ContextMenu {
                    Repeater {
                        model: page.langs
                        MenuItem { text: modelData.name }
                    }
                }
                onCurrentIndexChanged: page.comboAChanged(currentIndex)
            }

            SectionHeader { text: qsTr("Second person") }

            ComboBox {
                id: comboB
                width: parent.width
                label: qsTr("Language")
                currentIndex: page.indexB
                menu: ContextMenu {
                    Repeater {
                        model: page.langs
                        MenuItem { text: modelData.name }
                    }
                }
                onCurrentIndexChanged: page.comboBChanged(currentIndex)
            }

            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                wrapMode: Text.Wrap
                visible: page.warning !== ""
                color: "#ff6b6b"
                font.pixelSize: Theme.fontSizeSmall
                text: page.warning
            }

            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                wrapMode: Text.Wrap
                color: Theme.secondaryColor
                font.pixelSize: Theme.fontSizeExtraSmall
                text: page.newChat
                      ? qsTr("The current conversation stays in History.")
                      : qsTr("Changing languages starts a new conversation. Saved chats keep their languages.")
            }

            Button {
                anchors.horizontalCenter: parent.horizontalCenter
                text: page.newChat ? qsTr("Start chat") : qsTr("Save")
                onClicked: page.save()
            }
        }
    }
}
