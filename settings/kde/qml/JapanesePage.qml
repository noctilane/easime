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

        AdvancedSection {
            Kirigami.FormLayout {
                Layout.fillWidth: true

                QQC2.ComboBox {
                    objectName: "japanese-kana-mode"
                    Kirigami.FormData.label: Tr.t("기본 가나 모드:")
                    readonly property var codes: ["hiragana", "katakana"]
                    model: [
                        Tr.t("히라가나 (あ, 기본값)"),
                        Tr.t("가타카나 (ア)")
                    ]
                    currentIndex: Math.max(0, codes.indexOf(EasimeSettings.japaneseKanaMode))
                    onActivated: index => {
                        EasimeSettings.applyJapaneseKanaMode(codes[index])
                        currentIndex = Qt.binding(() => Math.max(0, codes.indexOf(EasimeSettings.japaneseKanaMode)))
                    }
                }

                QQC2.ComboBox {
                    objectName: "japanese-punctuation-style"
                    Kirigami.FormData.label: Tr.t("문장부호 스타일:")
                    readonly property var codes: ["japanese", "ascii"]
                    model: [
                        Tr.t("일본어 문장부호 (、。・, 기본값)"),
                        Tr.t("영문 문장부호 (, . /)")
                    ]
                    currentIndex: Math.max(0, codes.indexOf(EasimeSettings.japanesePunctuationStyle))
                    onActivated: index => {
                        EasimeSettings.applyJapanesePunctuationStyle(codes[index])
                        currentIndex = Qt.binding(() => Math.max(0, codes.indexOf(EasimeSettings.japanesePunctuationStyle)))
                    }
                }

                QQC2.CheckBox {
                    objectName: "japanese-commit-punctuation"
                    Kirigami.FormData.label: Tr.t("문장부호 자동 확정:")
                    text: Tr.t("문장부호를 입력하면 조합 중인 가나를 바로 확정하기")
                    checked: EasimeSettings.japaneseCommitPunctuation
                    onToggled: {
                        EasimeSettings.applyJapaneseCommitPunctuation(checked)
                        checked = Qt.binding(() => EasimeSettings.japaneseCommitPunctuation)
                    }
                }

                QQC2.CheckBox {
                    objectName: "japanese-quick-conversion-keys"
                    Kirigami.FormData.label: Tr.t("빠른 변환 키:")
                    text: Tr.t("F6(히라가나)·F7(가타카나)·F8(반각)·F9(전각)·F10(영문) 사용하기")
                    checked: EasimeSettings.japaneseQuickConversionKeys
                    onToggled: {
                        EasimeSettings.applyJapaneseQuickConversionKeys(checked)
                        checked = Qt.binding(() => EasimeSettings.japaneseQuickConversionKeys)
                    }
                }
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
