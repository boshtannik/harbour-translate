import QtQuick 2.6
import Sailfish.Silica 1.0
import "../components"

Page {
    id: page

    property var messagesA: []
    property var messagesB: []
    property string missingSize: ""
    // Общая позиция списков: пузыри в обоих чатах всегда показывают
    // одну и ту же фразу, даже если тексты разной длины.
    property int syncedIndex: -1

    // Должна быть функцией Page: обработчики ниже вызывают её как page.rebuild().
    function rebuild() {
        if (typeof bridge === "undefined")
            return
        var items = []
        try {
            items = JSON.parse(bridge.messages)
        } catch (e) {
            items = []
        }
        var a = []
        var b = []
        for (var i = 0; i < items.length; i++) {
            var m = items[i]
            if (m.speaker_lang === bridge.lang_a || m.target_lang === bridge.lang_a)
                a.push(m)
            if (m.speaker_lang === bridge.lang_b || m.target_lang === bridge.lang_b)
                b.push(m)
        }
        messagesA = a
        messagesB = b
    }

    // Меню приложения должно быть внутри SilicaFlickable — иначе Silica его не покажет.
    SilicaFlickable {
        id: content
        anchors.fill: parent
        contentWidth: width
        contentHeight: height

        AppMenu { }

    Component.onCompleted: {
        if (typeof bridge !== "undefined") {
            bridge.missing_models()
            missingSize = bridge.missing_size()
            rebuild()
        }
    }

    Connections {
        target: (typeof bridge !== "undefined") ? bridge : null
        onMessages_changed: page.rebuild()
        onLanguages_changed: page.rebuild()
        onNeeds_setup_changed: page.missingSize = bridge.missing_size()
    }

    PageHeader {
        id: header
        title: (typeof bridge !== "undefined")
            ? app.languageName(bridge.lang_a) + " ↔ " + app.languageName(bridge.lang_b)
            : qsTr("Translate")
    }

    // Первый запуск и подготовка: только языки и прогресс, без слова «модель».
    Column {
        id: setupBanner
        anchors {
            top: header.bottom
            left: parent.left
            right: parent.right
            leftMargin: Theme.horizontalPageMargin
            rightMargin: Theme.horizontalPageMargin
        }
        spacing: Theme.paddingSmall
        visible: (typeof bridge !== "undefined")
                 && (bridge.needs_languages || bridge.needs_setup)

        Label {
            width: parent.width
            visible: bridge.needs_languages
            wrapMode: Text.Wrap
            color: Theme.highlightColor
            text: qsTr("Choose the two languages for this conversation")
        }

        Button {
            width: parent.width
            visible: bridge.needs_languages
            text: qsTr("Choose languages")
            onClicked: app.openLanguages()
        }

        Label {
            width: parent.width
            visible: bridge.needs_setup && !bridge.needs_languages
            wrapMode: Text.Wrap
            color: Theme.highlightColor
            text: bridge.dl_busy ? qsTr("Getting ready…") + " " + bridge.dl_label
                                 : qsTr("Getting ready for the first conversation")
        }

        Button {
            width: parent.width
            visible: bridge.needs_setup && !bridge.needs_languages && !bridge.dl_busy
            text: qsTr("Continue") + (page.missingSize !== "" ? " (" + page.missingSize + ")" : "")
            onClicked: {
                if (typeof bridge !== "undefined")
                    bridge.download_models()
            }
        }
    }

    Item {
        id: chatArea
        clip: true
        anchors {
            top: setupBanner.visible ? setupBanner.bottom : header.bottom
            left: parent.left
            right: parent.right
            bottom: inputPanel.top
        }

        // Два чата в одном горизонтальном Flickable: свайп влево/вправо.
        Flickable {
            id: chats
            anchors.fill: parent
            // Без clip второй чат (x = page.width) рисуется за пределами
            // страницы и «залезет» на экран выбора языков при свайпе назад.
            clip: true
            contentWidth: page.width * 2
            contentHeight: height
            // В SFOS Qt 5.6 enum называется HorizontalFlick (не HorizontalFlickable).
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
                height: chats.height
                lang: (typeof bridge !== "undefined") ? bridge.lang_a : ""
                langA: (typeof bridge !== "undefined") ? bridge.lang_a : ""
                languageName: app.languageName(lang)
                messageList: page.messagesA
                externalIndex: page.syncedIndex
                onScrollSynced: page.syncedIndex = index
            }

            ChatView {
                x: page.width
                width: page.width
                height: chats.height
                lang: (typeof bridge !== "undefined") ? bridge.lang_b : ""
                langA: (typeof bridge !== "undefined") ? bridge.lang_a : ""
                languageName: app.languageName(lang)
                messageList: page.messagesB
                externalIndex: page.syncedIndex
                onScrollSynced: page.syncedIndex = index
            }
        }

        // Общий спиннер виден в обоих чатах до завершения обработки.
        BusyIndicator {
            anchors.centerIn: parent
            size: BusyIndicatorSize.Large
            running: (typeof bridge !== "undefined") && bridge.status === "processing"
            visible: running
        }

        Label {
            anchors {
                left: parent.left
                right: parent.right
                bottom: parent.bottom
                leftMargin: Theme.horizontalPageMargin
                rightMargin: Theme.horizontalPageMargin
                bottomMargin: Theme.paddingMedium
            }
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            color: Theme.highlightColor
            font.pixelSize: Theme.fontSizeSmall
            visible: (typeof bridge !== "undefined") && bridge.stage !== "" && bridge.stage !== "idle"
            text: {
                if (typeof bridge === "undefined")
                    return ""
                switch (bridge.stage) {
                case "recording": return qsTr("Listening…")
                case "transcribing": return qsTr("Recognising…")
                case "translating": return qsTr("Translating…")
                case "speaking": return qsTr("Speaking…")
                default: return ""
                }
            }
        }
    }

    Label {
        anchors {
            left: parent.left
            right: parent.right
            bottom: inputPanel.top
            leftMargin: Theme.horizontalPageMargin
            rightMargin: Theme.horizontalPageMargin
        }
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        color: "#ff6b6b"
        font.pixelSize: Theme.fontSizeSmall
        visible: (typeof bridge !== "undefined") && bridge.error !== ""
        text: (typeof bridge !== "undefined") ? bridge.error : ""
    }

    Item {
        id: inputPanel
        anchors {
            left: parent.left
            right: parent.right
            bottom: parent.bottom
        }
        height: Theme.itemSizeExtraLarge + Theme.paddingLarge * 2

        MicButton {
            id: micA
            anchors {
                left: parent.left
                leftMargin: Theme.horizontalPageMargin
                bottom: parent.bottom
                bottomMargin: Theme.paddingLarge
            }
            enabled: (typeof bridge !== "undefined")
                     && !bridge.needs_languages
                     && !bridge.needs_setup
                     && bridge.status !== "processing"
            langCode: (typeof bridge !== "undefined") ? bridge.lang_a : ""
            languageName: app.languageName(langCode)

            onStartRecording: {
                if (typeof bridge !== "undefined")
                    bridge.ptt_start(lang)
            }
            onStopRecording: {
                if (typeof bridge !== "undefined")
                    bridge.ptt_stop(lang)
            }
        }

        MicButton {
            id: micB
            anchors {
                right: parent.right
                rightMargin: Theme.horizontalPageMargin
                bottom: parent.bottom
                bottomMargin: Theme.paddingLarge
            }
            enabled: micA.enabled
            langCode: (typeof bridge !== "undefined") ? bridge.lang_b : ""
            languageName: app.languageName(langCode)

            onStartRecording: {
                if (typeof bridge !== "undefined")
                    bridge.ptt_start(lang)
            }
            onStopRecording: {
                if (typeof bridge !== "undefined")
                    bridge.ptt_stop(lang)
            }
        }

        // Две точки показывают активный чат; нажатие переключает его же.
        // Основной жест — свайп влево/вправо по области чатов.
        MouseArea {
            anchors {
                horizontalCenter: parent.horizontalCenter
                bottom: parent.bottom
                bottomMargin: Theme.paddingLarge
            }
            width: indicatorDots.width + Theme.paddingLarge
            height: Theme.itemSizeSmall

            onClicked: {
                var next = (chats.activeIndex === 0) ? 1 : 0
                snapAnimation.to = next * chats.width
                snapAnimation.start()
            }

            Row {
                id: indicatorDots
                anchors.centerIn: parent
                spacing: Theme.paddingSmall

                Rectangle {
                    width: Theme.paddingSmall
                    height: width
                    radius: width / 2
                    color: chats.activeIndex === 0 ? Theme.highlightColor : Theme.secondaryColor
                    opacity: chats.activeIndex === 0 ? 1.0 : 0.5
                }

                Label {
                    font.pixelSize: Theme.fontSizeExtraSmall
                    color: Theme.secondaryColor
                    text: "↔"
                }

                Rectangle {
                    width: Theme.paddingSmall
                    height: width
                    radius: width / 2
                    color: chats.activeIndex === 1 ? Theme.highlightColor : Theme.secondaryColor
                    opacity: chats.activeIndex === 1 ? 1.0 : 0.5
                }
            }
        }
    }
    }
}
