import QtQuick 2.6
import Sailfish.Silica 1.0

// Shared "get ready" card for offline components. It lists exactly what is
// missing (speech recognition, voices, translation), how much has to be
// downloaded, and shows real progress while downloading.
Item {
    id: root

    // "voice" = full speech chat components for the current pair;
    // "text"  = translation models only for fromLang → toLang (both ways).
    property string mode: "voice"
    property string fromLang: ""
    property string toLang: ""
    property bool active: true
    property string heading: qsTr("Offline components")
    property string explanation: qsTr("Download the components needed for this language pair. A large download over Wi-Fi is recommended.")
    property var components: []
    property int totalBytes: 0

    readonly property bool busy: (typeof bridge !== "undefined") && bridge.dl_busy
    readonly property bool hasMissing: components.length > 0
                                 || (mode !== "text" && typeof bridge !== "undefined"
                                     && bridge.needs_setup)
    width: parent ? parent.width : 0
    height: visible ? contentColumn.height + 2 * Theme.paddingMedium : 0
    visible: active && hasMissing

    function sizeText(bytes) {
        if (bytes >= 1000000000)
            return (bytes / 1000000000).toFixed(2) + " GB"
        if (bytes >= 1000000)
            return Math.max(1, Math.round(bytes / 1000000)) + " MB"
        return Math.max(1, Math.round(bytes / 1000)) + " KB"
    }

    function parseComponents() {
        var items = []
        if (typeof bridge !== "undefined") {
            try {
                var text = root.mode === "text"
                        ? bridge.missing_components_text(root.fromLang, root.toLang)
                        : bridge.missing_components()
                items = JSON.parse(text)
            } catch (e) {
                console.log("PreparationPanel: bad components JSON: " + e)
                items = []
            }
        }
        var total = 0
        for (var i = 0; i < items.length; i++)
            total += Number(items[i].bytes || 0)
        root.totalBytes = total
        root.components = items
    }

    function startDownload() {
        if (typeof bridge === "undefined")
            return
        if (root.mode === "text")
            bridge.download_models_text(root.fromLang, root.toLang)
        else
            bridge.download_models()
    }

    Component.onCompleted: parseComponents()
    onFromLangChanged: if (root.mode === "text") parseComponents()
    onToLangChanged: if (root.mode === "text") parseComponents()
    onActiveChanged: if (active) parseComponents()

    Connections {
        target: (typeof bridge !== "undefined") ? bridge : null
        onNeeds_setup_changed: root.parseComponents()
        onLanguages_changed: root.parseComponents()
        onDl_busy_changed: root.parseComponents()
        onError_changed: root.parseComponents()
    }

    Rectangle {
        anchors.fill: parent
        radius: Theme.paddingMedium
        color: Theme.rgba(Theme.highlightBackgroundColor, 0.22)
        border.width: 1
        border.color: Theme.rgba(Theme.highlightColor, 0.22)
    }

    Column {
        id: contentColumn

        x: Theme.paddingMedium
        y: Theme.paddingMedium
        width: parent.width - 2 * Theme.paddingMedium
        spacing: Theme.paddingSmall

        Label {
            width: parent.width
            wrapMode: Text.Wrap
            text: root.heading
            color: Theme.highlightColor
            font.pixelSize: Theme.fontSizeMedium
        }

        Label {
            width: parent.width
            visible: root.explanation.length > 0
            wrapMode: Text.Wrap
            text: root.explanation
            color: Theme.secondaryColor
            font.pixelSize: Theme.fontSizeSmall
        }

        Column {
            width: parent.width
            spacing: Theme.paddingSmall / 2
            visible: root.components.length > 0

            Repeater {
                model: root.components

                Item {
                    width: parent.width
                    height: itemLabel.height

                    Label {
                        id: bytesLabel
                        anchors.right: parent.right
                        visible: Number(modelData.bytes || 0) > 0
                        text: visible ? root.sizeText(modelData.bytes) : ""
                        font.pixelSize: Theme.fontSizeSmall
                        color: Theme.secondaryColor
                    }

                    Label {
                        id: itemLabel
                        width: parent.width - (bytesLabel.visible
                                              ? bytesLabel.width + Theme.paddingSmall : 0)
                        wrapMode: Text.Wrap
                        text: modelData.label
                        font.pixelSize: Theme.fontSizeSmall
                        color: Theme.primaryColor
                    }
                }
            }
        }

        Item {
            width: parent.width
            height: totalLabel.height

            Label {
                id: totalLabel
                anchors.right: parent.right
                visible: root.components.length > 0 ? root.totalBytes > 0
                                                    : true
                text: root.components.length > 0
                      ? (root.totalBytes > 0
                         ? qsTr("Total: %1").arg(root.sizeText(root.totalBytes))
                         : "")
                      : qsTr("Package files are missing")
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.highlightColor
            }
        }

        Column {
            width: parent.width
            spacing: Theme.paddingSmall
            visible: root.busy

            Rectangle {
                width: parent.width
                height: Theme.paddingSmall
                radius: height / 2
                color: Theme.rgba(Theme.secondaryColor, 0.25)

                Rectangle {
                    width: parent.width * Math.max(0, Math.min(1,
                           (typeof bridge !== "undefined" ? bridge.dl_percent : 0) / 100))
                    height: parent.height
                    radius: parent.radius
                    color: Theme.highlightColor
                }
            }

            Label {
                width: parent.width
                wrapMode: Text.Wrap
                text: (typeof bridge !== "undefined") ? bridge.dl_label : ""
                color: Theme.primaryColor
                font.pixelSize: Theme.fontSizeSmall
            }

            Label {
                width: parent.width
                wrapMode: Text.Wrap
                text: qsTr("Keep the app open while the components download.")
                color: Theme.secondaryColor
                font.pixelSize: Theme.fontSizeExtraSmall
            }
        }

        Button {
            anchors.horizontalCenter: parent.horizontalCenter
            visible: !root.busy
            text: root.totalBytes > 0
                  ? qsTr("Download %1").arg(root.sizeText(root.totalBytes))
                  : qsTr("Download")
            onClicked: root.startDownload()
        }
    }
}
