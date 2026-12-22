import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.easime.settings
import "tr.js" as Tr

Kirigami.ScrollablePage {
    id: page

    title: Tr.t("日本語")

    function openClearDialog() { confirmClear.open() }
    function acceptClearDialog() { confirmClear.accept() }

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        Messages {
            Layout.fillWidth: true
        }

        Kirigami.FormLayout {
            Layout.fillWidth: true

            QQC2.CheckBox {
                id: learning
                objectName: "japanese-learning"
                Kirigami.FormData.label: Tr.t("변환 학습:")
                text: Tr.t("마지막으로 고른 후보를 첫 후보로 기억하기")
                checked: EasimeSettings.japaneseLearning
                onToggled: {
                    EasimeSettings.applyJapaneseLearning(checked)
                    checked = Qt.binding(() => EasimeSettings.japaneseLearning)
                }
            }

            QQC2.Label {
                Layout.fillWidth: true
                Layout.maximumWidth: Kirigami.Units.gridUnit * 28
                wrapMode: Text.WordWrap
                text: Tr.t("같은 읽기에서 마지막으로 고른 후보만 이 기기에 저장합니다. 외부로 전송하지 않습니다.")
            }

            QQC2.Button {
                objectName: "clear-japanese-learning"
                Kirigami.FormData.label: Tr.t("학습 기록:")
                text: Tr.t("기록 지우기")
                icon.name: "edit-clear"
                onClicked: page.openClearDialog()
            }
        }
    }

    Kirigami.PromptDialog {
        id: confirmClear

        title: Tr.t("일본어 학습 기록을 지울까요?")
        subtitle: Tr.t("이 기기에 저장된 일본어 후보 학습 기록을 삭제합니다. 설정 파일과 사전은 바뀌지 않습니다.")
        standardButtons: Kirigami.Dialog.Ok | Kirigami.Dialog.Cancel
        onAccepted: EasimeSettings.clearJapaneseLearning()
    }
}
