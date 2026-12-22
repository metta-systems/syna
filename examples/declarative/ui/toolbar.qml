import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: root
    required property string documentTitle
    required property bool documentDirty
    signal saveDocument()
    spacing: 6

    RowLayout {
        id: toolbar
        spacing: 12
        Label {
            id: title
            text: root.documentTitle
        }
        Button {
            id: save
            text: qsTr("Save", "document action")
            enabled: root.documentDirty
            onClicked: root.saveDocument()
        }
    }
    TextField {
        id: subject
        Accessible.name: qsTr("Subject")
        Layout.preferredWidth: 320
        Layout.preferredHeight: 32
    }
    TextArea {
        id: notes
        Accessible.name: qsTr("Notes")
        Layout.preferredWidth: 320
        Layout.preferredHeight: 96
    }
}
