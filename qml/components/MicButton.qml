import QtQuick 2.6
import Sailfish.Silica 1.0

// Кнопка push-to-talk: иконка и подпись языка говорящего внутри кнопки.
IconButton {
    id: control

    property string langCode: ""
    property string languageName: ""

    signal startRecording(string lang)
    signal stopRecording(string lang)

    width: Theme.itemSizeExtraLarge
    height: width

    icon.source: "image://theme/icon-m-mic"
    icon.sourceSize.width: Theme.iconSizeLarge
    icon.sourceSize.height: Theme.iconSizeLarge
    icon.anchors.verticalCenterOffset: -Theme.paddingMedium

    onPressed: control.startRecording(control.langCode)
    onReleased: control.stopRecording(control.langCode)

    Label {
        anchors {
            left: parent.left
            right: parent.right
            bottom: parent.bottom
            bottomMargin: Theme.paddingSmall
        }
        horizontalAlignment: Text.AlignHCenter
        elide: Text.ElideRight
        font.pixelSize: Theme.fontSizeExtraSmall
        color: control.enabled ? Theme.highlightColor : Theme.secondaryColor
        text: control.languageName
    }
}
