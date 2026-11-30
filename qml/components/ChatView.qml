import QtQuick 2.6
import Sailfish.Silica 1.0

// Один из двух чатов. В пузыре — только текст языка этого чата.
SilicaListView {
    id: view

    property string lang: ""
    property string langA: ""
    property string languageName: ""
    property var messageList: []
    property bool readOnly: false

    // Индекс фразы, которую показывают оба чата. Синхронизация по индексу,
    // а не по contentY: тексты на разных языках имеют разную высоту.
    //
    // externalIndex — привязка к общему значению на странице. Её нельзя
    // присваивать здесь: присваивание разорвало бы binding и чат перестал бы
    // получать позицию из второго чата. Свою позицию храним отдельно.
    property int externalIndex: -1
    property int selfIndex: -1
    signal scrollSynced(int index)
    property bool applyingExternal: false
    property int previousCount: 0

    model: messageList
    clip: true
    spacing: Theme.paddingMedium
    topMargin: Theme.paddingLarge
    bottomMargin: Theme.paddingLarge

    function applyIndex(index) {
        if (index < 0 || index >= count || applyingExternal)
            return
        applyingExternal = true
        positionViewAtIndex(index, ListView.Beginning)
        applyingExternal = false
        selfIndex = index
    }

    onExternalIndexChanged: {
        if (externalIndex >= 0 && externalIndex !== selfIndex)
            applyIndex(externalIndex)
    }

    onMessageListChanged: {
        if (count === 0) {
            previousCount = 0
            selfIndex = -1
            return
        }
        // Новая фраза должна быть видна сразу; при простом обновлении текста
        // сохраняем уже синхронизированную позицию.
        var grew = count > previousCount
        previousCount = count
        var index = grew ? count - 1
                         : (selfIndex >= 0 ? Math.min(selfIndex, count - 1) : count - 1)
        applyIndex(index)
        scrollSynced(index)
    }

    onMovementEnded: {
        if (applyingExternal || count === 0)
            return
        var index = indexAt(width / 2, contentY + height / 2)
        if (index < 0)
            index = 0
        if (index >= count)
            index = count - 1
        if (index !== selfIndex) {
            selfIndex = index
            scrollSynced(index)
        }
    }

    delegate: Item {
        id: messageItem
        width: view.width
        height: bubble.height + Theme.paddingMedium

        // В SFOS Qt 5.6 роли JS-массива надёжнее читать через modelData.
        // `model` оставляем как запасной вариант.
        property var itemData: (typeof modelData !== "undefined" && modelData !== null)
                               ? modelData : model
        property bool mine: itemData.speaker_lang === view.lang
        // В чате всегда текст языка этого чата, независимо от того, кто говорил.
        // Фраза от A: original = A, translated = B; фраза от B — наоборот.
        property string bubbleText: {
            var text = ""
            if (view.lang === itemData.speaker_lang)
                text = itemData.original_text || ""
            else if (view.lang === itemData.target_lang)
                text = itemData.translated_text || ""
            if (text !== "")
                return text
            return itemData.state === "failed" ? qsTr("Failed") : ""
        }
        property bool speakingHere: (typeof bridge !== "undefined")
                                    && bridge.tts_busy
                                    && Number(bridge.speaking_id) === Number(itemData.id)

        Column {
            id: bubble
            anchors {
                left: parent.left
                right: parent.right
                leftMargin: mine ? Theme.horizontalPageMargin : Theme.horizontalPageMargin * 2
                rightMargin: mine ? Theme.horizontalPageMargin * 2 : Theme.horizontalPageMargin
            }
            spacing: Theme.paddingSmall

            Rectangle {
                id: bubbleRect
                // Прямо лево/право внутри отступов: раньше horizontalCenter
                // ставил центр пузыря на край и половина уходила за экран.
                width: Math.min(parent.width, Theme.itemSizeHuge * 3)
                x: mine ? parent.width - width : 0
                height: textLabel.height + 2 * Theme.paddingMedium
                        + (speakerRow.visible ? speakerRow.height + Theme.paddingSmall : 0)
                color: mine ? Theme.rgba(Theme.highlightColor, 0.18)
                            : Theme.rgba(Theme.secondaryHighlightColor, 0.12)
                radius: Theme.paddingMedium
                border.width: 1
                border.color: Theme.rgba(Theme.highlightColor, 0.25)

                Label {
                    id: textLabel
                    anchors {
                        left: parent.left
                        right: parent.right
                        top: parent.top
                        leftMargin: Theme.paddingMedium
                        rightMargin: Theme.paddingMedium
                        topMargin: Theme.paddingMedium
                    }
                    wrapMode: Text.Wrap
                    color: Theme.primaryColor
                    font.pixelSize: Theme.fontSizeMedium
                    text: messageItem.bubbleText

                    // Пока фраза обрабатывается, текст ещё пуст.
                    BusyIndicator {
                        anchors.centerIn: parent
                        size: BusyIndicatorSize.Small
                        running: itemData.state === "processing"
                        visible: running
                    }
                }

                // Иконка озвучки сидит прямо в пузыре, под текстом.
                Row {
                    id: speakerRow
                    z: 2
                    anchors {
                        horizontalCenter: parent.horizontalCenter
                        bottom: parent.bottom
                        bottomMargin: Theme.paddingSmall
                    }
                    spacing: Theme.paddingMedium
                    visible: !view.readOnly && itemData.state === "ready"
                             && (typeof bridge !== "undefined")

                    IconButton {
                        width: Theme.itemSizeSmall
                        height: Theme.itemSizeSmall
                        icon.source: messageItem.speakingHere
                            ? "image://theme/icon-m-stop"
                            : "image://theme/icon-m-speaker-on"
                        icon.sourceSize.width: Theme.iconSizeSmall
                        icon.sourceSize.height: Theme.iconSizeSmall

                        onClicked: {
                            if (messageItem.speakingHere) {
                                app.stopSpeaking()
                            } else {
                                app.armPlayback()
                                bridge.speak(String(itemData.id), view.lang)
                            }
                        }

                        BusyIndicator {
                            anchors.centerIn: parent
                            size: BusyIndicatorSize.Small
                            running: messageItem.speakingHere
                            visible: running
                        }
                    }
                }
            }

            Label {
                width: parent.width
                visible: itemData.state === "failed"
                wrapMode: Text.Wrap
                color: "#ff6b6b"
                font.pixelSize: Theme.fontSizeExtraSmall
                text: itemData.error || ""
            }
        }
    }

    ViewPlaceholder {
        enabled: messageList.length === 0
        text: qsTr("No messages yet")
        hintText: view.readOnly ? "" : qsTr("Hold a language button below to speak")
    }
}
