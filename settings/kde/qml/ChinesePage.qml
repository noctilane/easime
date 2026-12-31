import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.easime.settings
import "tr.js" as Tr

// The settings of both Chinese languages (simplified and traditional).
Kirigami.ScrollablePage {
    id: page

    title: Tr.t("中文")

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        Messages {
            Layout.fillWidth: true
        }

        QQC2.Label {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: Tr.t("병음을 치면 후보가 바로 나옵니다. Space는 강조된 후보를, 숫자 키는 그 번호의 후보를 고르고, Enter는 친 글자를 그대로 넣습니다. 성조는 치지 않으며 ü는 v로 칩니다.")
        }

        Kirigami.FormLayout {
            Layout.fillWidth: true

            QQC2.CheckBox {
                objectName: "chinese-learning"
                Kirigami.FormData.label: Tr.t("변환 학습:")
                text: Tr.t("마지막으로 고른 후보를 첫 후보로 기억하기")
                checked: EasimeSettings.chineseLearning
                onToggled: {
                    EasimeSettings.applyChineseLearning(checked)
                    checked = Qt.binding(() => EasimeSettings.chineseLearning)
                }
            }

            QQC2.Label {
                Layout.fillWidth: true
                Layout.maximumWidth: Kirigami.Units.gridUnit * 28
                wrapMode: Text.WordWrap
                text: Tr.t("같은 병음에서 고른 후보만 이 기기에 저장합니다. 외부로 전송하지 않습니다.")
            }

            QQC2.Button {
                objectName: "clear-chinese-learning"
                Kirigami.FormData.label: Tr.t("학습 기록:")
                text: Tr.t("기록 지우기")
                icon.name: "edit-clear"
                onClicked: confirmClear.open()
            }
        }

        AdvancedSection {
            Kirigami.FormLayout {
                Layout.fillWidth: true

                QQC2.ComboBox {
                    objectName: "chinese-punctuation-style"
                    Kirigami.FormData.label: Tr.t("문장부호 스타일:")
                    readonly property var codes: ["chinese", "ascii"]
                    model: [
                        Tr.t("중국어 문장부호 (，。？！, 기본값)"),
                        Tr.t("영문 문장부호 (, . ? !)")
                    ]
                    currentIndex: Math.max(0, codes.indexOf(EasimeSettings.chinesePunctuationStyle))
                    onActivated: index => {
                        EasimeSettings.applyChinesePunctuationStyle(codes[index])
                        currentIndex = Qt.binding(() => Math.max(0, codes.indexOf(EasimeSettings.chinesePunctuationStyle)))
                    }
                }
            }
        }
    }

    Kirigami.PromptDialog {
        id: confirmClear

        title: Tr.t("중국어 학습 기록을 지울까요?")
        subtitle: Tr.t("이 기기에 저장된 중국어 후보 학습 기록(간체와 번체)을 삭제합니다. 설정 파일과 사전은 바뀌지 않습니다.")
        standardButtons: Kirigami.Dialog.Ok | Kirigami.Dialog.Cancel
        onAccepted: EasimeSettings.clearChineseLearning()
    }
}
