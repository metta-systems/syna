import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: root
    spacing: 16
    Label { id: title; text: "Reading list" }
    Button { id: add; text: "Add a book" }
}
