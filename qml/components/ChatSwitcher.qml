import QtQuick 2.6
import Sailfish.Silica 1.0

// Two tappable language tabs above the chats. They show both sides of the
// conversation and clearly highlight which chat is currently visible; swiping
// the chat still works as before.
Item {
    id: root

    property string langA: ""
    property string langB: ""
    property int activeIndex: 0

    signal selected(int index)

    width: parent ? parent.width : 0
    height: Theme.itemSizeSmall

    Row {
        anchors.fill: parent

        Repeater {
            model: [root.langA, root.langB]

            delegate: BackgroundItem {
                width: parent.width / 2
                height: parent.height

                Label {
                    anchors.centerIn: parent
                    width: parent.width - 2 * Theme.paddingMedium
                    horizontalAlignment: Text.AlignHCenter
                    elide: Text.ElideRight
                    text: app.languageName(modelData)
                    font.pixelSize: Theme.fontSizeSmall
                    font.bold: root.activeIndex === index
                    color: root.activeIndex === index
                           ? Theme.highlightColor : Theme.secondaryColor
                }

                Rectangle {
                    anchors {
                        left: parent.left
                        right: parent.right
                        bottom: parent.bottom
                        leftMargin: Theme.paddingLarge
                        rightMargin: Theme.paddingLarge
                    }
                    height: 2
                    radius: 1
                    color: Theme.highlightColor
                    visible: root.activeIndex === index
                }

                onClicked: root.selected(index)
            }
        }
    }
}
