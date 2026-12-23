// Collapsible progressive-disclosure section for fine-grained customization.
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import "tr.js" as Tr

ColumnLayout {
    id: section

    property string title: Tr.t("고급 설정")
    property bool expanded: false
    default property alias content: body.data

    Layout.fillWidth: true
    spacing: Kirigami.Units.smallSpacing

    Kirigami.Separator {
        Layout.fillWidth: true
    }

    QQC2.ToolButton {
        objectName: "advanced-toggle"
        Layout.fillWidth: true
        checkable: true
        checked: section.expanded
        icon.name: section.expanded ? "arrow-down" : "arrow-right"
        text: section.title
        font.bold: true
        onToggled: section.expanded = checked
    }

    ColumnLayout {
        id: body
        Layout.fillWidth: true
        Layout.leftMargin: Kirigami.Units.largeSpacing
        spacing: Kirigami.Units.largeSpacing
        visible: section.expanded
    }
}
