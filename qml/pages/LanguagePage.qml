import QtQuick 2.6
import Sailfish.Silica 1.0
import "../components"

// Выбор пары языков. Список приходит из каталога ядра (bridge.languages),
// поэтому новый язык появляется здесь без правки QML.
// Dialog: свайп вперёд — применить, свайп назад — отмена (обычный жест Silica).
Dialog {
    id: page

    property var langs: []
    property int indexA: -1
    property int indexB: -1
    property string warning: ""
    property bool swapping: false
    // Пока заполняем списки из сохранённых настроек, не меняем пару автоматически.
    property bool loading: true
    // При создании нового чата языки выбираются заново, и даже та же пара
    // должна дать отдельную пустую сессию.
    property bool newChat: false
    property bool fromHistory: false

    // canAccept не даёт принять незаполненную форму или пару с одним языком.
    canAccept: indexA >= 0 && indexB >= 0 && indexA !== indexB
               && page.langs.length >= 2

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
        if (page.loading || page.swapping)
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
        if (page.loading || page.swapping)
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

    // currentIndex намеренно не привязан к page.index*: присваивание в
    // onCurrentIndexChanged разорвало бы binding, и сохранённые языки
    // пропали бы из вида. Применяем индексы сами, когда пункты меню уже есть.
    function applyIndices() {
        page.loading = true
        comboA.currentIndex = page.indexA
        comboB.currentIndex = page.indexB
        page.loading = false
    }

    function reload() {
        page.langs = parseLanguages()
        indexA = indexOfCode((typeof bridge !== "undefined") ? bridge.lang_a : "")
        indexB = indexOfCode((typeof bridge !== "undefined") ? bridge.lang_b : "")
        applyIndices()
        // На всякий случай повторяем на следующем тике: Silica может создавать
        // пункты ComboBox лениво, и первый вызов застанет пустое меню.
        indexTimer.start()
    }

    Timer {
        id: indexTimer
        interval: 0
        repeat: false
        onTriggered: page.applyIndices()
    }

    Component.onCompleted: {
        // Из History после сохранения возвращаемся сразу в чат, минуя список.
        if (page.newChat && page.fromHistory) {
            page.acceptDestination = Qt.resolvedUrl("MainPage.qml")
            page.acceptDestinationAction = PageStackAction.Replace
        }
    }

    onOpened: page.reload()

    Connections {
        target: (typeof bridge !== "undefined") ? bridge : null
        onLanguages_changed: page.reload()
    }

    // Dialog сам снимается со стека; здесь только применяем выбор.
    function apply() {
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
    }

    onDone: {
        if (result === DialogResult.Accepted)
            page.apply()
    }

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height

        Column {
            id: column
            width: parent.width
            spacing: Theme.paddingMedium

            DialogHeader { }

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
        }
    }
}
