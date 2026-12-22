pragma ComponentBehavior: Bound
import QtQuick
import "controls"

Absolute {
    id: root
    required property real viewportWidth
    required property string initialSource
    required property var headings
    required property bool editing
    required property bool findOpen
    required property bool findMissed
    required property string wordCount
    required property string lastEditor

    signal navigate(int headingId)
    signal switchTheme()
    signal typography()
    signal toggle()
    signal scrollTop()

    readonly property bool compact: root.viewportWidth < 560
    readonly property real inset: root.compact ? 14 : 154
    readonly property real footerBottom: root.compact ? 64 : 10

    Pane {
        id: pane
        width: root.viewportWidth
        y: 0
        insetBottom: 0
        Tracks {
            columns: [root.viewportWidth >= 740 ? 224 : 0, "1fr"]
            rows: ["1fr", root.compact ? 110 : 64]
            ReaderColumn {
                id: outline
                gridRowSpan: 2
                spacing: 19
                paddingTop: 40
                paddingLeft: 22
                paddingRight: 12
                Repeater {
                    model: root.headings
                    delegate: HeadingButton {
                        required property var modelData
                        text: modelData.title
                        onClicked: root.navigate(modelData.id)
                    }
                }
            }
            MarkdownView {
                id: document
                gridColumn: 1
                source: root.initialSource
            }
        }
        Absolute {
            id: controls
            ToolbarButton {
                id: theme
                text: qsTr("Theme")
                fontSize: 15
                x: 14; height: 40; insetBottom: 14; width: 82
                onClicked: root.switchTheme()
            }
            ToolbarButton {
                id: type
                text: "Aa"
                fontSize: 16
                x: 102; height: 40; insetBottom: 14; width: 48
                onClicked: root.typography()
            }
            ToolbarButton {
                id: mode
                text: root.editing ? qsTr("View") : qsTr("Edit")
                fontSize: 15
                insetRight: 60; height: 40; insetBottom: 14; width: 76
                onClicked: root.toggle()
            }
            ToolbarButton {
                id: top
                text: "↑"
                fontSize: 22
                insetRight: 14; height: 40; insetBottom: 14; width: 40
                onClicked: root.scrollTop()
            }
            ReaderColumn {
                id: status
                center: true
                x: root.inset; insetRight: root.inset
                insetBottom: root.footerBottom; height: 46; spacing: 2
                Loader {
                    active: !root.findOpen
                    sourceComponent: Text { id: count; text: root.wordCount }
                }
                Loader {
                    active: !root.findOpen
                    sourceComponent: Text { id: editor; text: root.lastEditor }
                }
            }
            Loader {
                active: root.findOpen
                sourceComponent: Absolute {
                    id: search
                    x: root.inset; insetRight: root.inset
                    insetBottom: root.footerBottom; height: 46
                    Text {
                        id: caption
                        text: root.findMissed ? qsTr("No match") : qsTr("Find")
                        x: 4; y: 12; width: 82
                    }
                    SearchField {
                        id: find
                        Accessible.name: qsTr("Find in document")
                        x: 90; insetRight: 4; y: 8; height: 30
                    }
                }
            }
        }
    }
    Absolute {
        id: divider
        x: root.viewportWidth; width: 8; y: 0; insetBottom: 0
    }
}
