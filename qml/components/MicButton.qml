import QtQuick 2.6
import Sailfish.Silica 1.0

// Большая кнопка push-to-talk с подписью языка говорящего.
IconButton {
    id: control

    property string langCode: ""
    property string languageName: ""
    property int buttonSize: Theme.itemSizeMedium * 3

    signal startRecording(string lang)
    signal stopRecording(string lang)

    width: buttonSize
    height: buttonSize
    icon.source: "image://theme/icon-m-mic"
    icon.sourceSize.width: buttonSize
    icon.sourceSize.height: buttonSize

    onPressed: control.startRecording(control.langCode)
    onReleased: control.stopRecording(control.langCode)

    Label {
        anchors {
            top: parent.bottom
            horizontalCenter: parent.horizontalCenter
        }
        width: control.width * 1.6
        horizontalAlignment: Text.AlignHCenter
        elide: Text.ElideRight
        font.pixelSize: Theme.fontSizeExtraSmall
        color: control.enabled ? Theme.highlightColor : Theme.secondaryColor
        text: control.languageName
    }
}
