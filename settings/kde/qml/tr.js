.pragma library

// Translations of the settings window, and the choice of the display language.
//
// The key is the Korean source text (like a gettext msgid). The table between
// the BEGIN and END lines is plain JSON, so tests/check_translations.py can
// read it.
//
// DRAFT: the English, Japanese and Chinese texts were written without review
// by a native speaker, which DESIGN.md (4.1) asks for. Say so in the window
// (isDraft) and do not call them reviewed until someone has.
//
// The language follows the system language. For trying another one, pass
// --ui-language=ko|en|ja|zh-Hant|zh-Hans to the program, or set LANGUAGE.

var languages = ["ko", "en", "ja", "zh-Hant", "zh-Hans"]

// BEGIN TABLE
var table = {
  "(없음)": {
    "en": "(none)",
    "ja": "（なし）",
    "zh-Hant": "（無）",
    "zh-Hans": "（无）"
  },
  "Backspace로 지우는 단위:": {
    "en": "What Backspace deletes:",
    "ja": "Backspace で消す単位:",
    "zh-Hant": "Backspace 刪除的單位：",
    "zh-Hans": "Backspace 删除的单位："
  },
  "KDE의 가상 키보드 설정을 바꿉니다.\n파일: %1\n지금 선택된 입력기: %2 → easime\n바꾼 뒤 다시 로그인하면 적용되며, 이 화면에서 언제든 되돌릴 수 있습니다.": {
    "en": "This changes KDE's virtual keyboard setting.\nFile: %1\nSelected input method now: %2 → easime\nIt takes effect after you log in again, and you can undo it here at any time.",
    "ja": "KDE の仮想キーボードの設定を変更します。\nファイル: %1\n現在選ばれている入力メソッド: %2 → easime\n再ログインすると反映されます。この画面でいつでも元に戻せます。",
    "zh-Hant": "將變更 KDE 的虛擬鍵盤設定。\n檔案：%1\n目前選用的輸入法：%2 → easime\n重新登入後生效，您隨時可在此畫面還原。",
    "zh-Hans": "将更改 KDE 的虚拟键盘设置。\n文件：%1\n当前选用的输入法：%2 → easime\n重新登录后生效，您随时可以在此界面还原。"
  },
  "easime 설정": {
    "en": "easime Settings",
    "ja": "easime 設定",
    "zh-Hant": "easime 設定",
    "zh-Hans": "easime 设置"
  },
  "easime 설정을 기본값으로 되돌리기": {
    "en": "Reset easime settings to defaults",
    "ja": "easime の設定を初期値に戻す",
    "zh-Hant": "將 easime 設定還原為預設值",
    "zh-Hans": "将 easime 设置恢复为默认值"
  },
  "easime가 아직 입력기로 선택되지 않았습니다. 선택하면 다음에 로그인할 때부터 easime로 입력합니다.": {
    "en": "easime is not selected as your input method yet. Once you select it, easime types from your next login.",
    "ja": "easime はまだ入力メソッドとして選ばれていません。選ぶと、次回のログインから easime で入力できます。",
    "zh-Hant": "尚未選用 easime 作為輸入法。選用後，下次登入起即可使用 easime 輸入。",
    "zh-Hans": "尚未选用 easime 作为输入法。选用后，下次登录起即可使用 easime 输入。"
  },
  "easime가 입력기로 선택되어 실행 중입니다. 글을 쓰는 곳에서 입력해 보세요. 입력되지 않으면 로그 파일을 확인하세요.": {
    "en": "easime is selected as the input method and running. Try typing where you write. If nothing is typed, check the log file.",
    "ja": "easime が入力メソッドとして選ばれ、動作中です。文章を書く場所で入力してみてください。入力できない場合はログファイルを確認してください。",
    "zh-Hant": "easime 已選為輸入法並正在執行。請在要寫字的地方試著輸入。若無法輸入，請查看記錄檔。",
    "zh-Hans": "easime 已选为输入法并正在运行。请在要写字的地方试着输入。若无法输入，请查看日志文件。"
  },
  "easime를 입력기로 사용할까요?": {
    "en": "Use easime as your input method?",
    "ja": "easime を入力メソッドとして使いますか？",
    "zh-Hant": "要將 easime 設為輸入法嗎？",
    "zh-Hans": "要将 easime 设为输入法吗？"
  },
  "easime를 입력기로 선택했습니다. 다시 로그인하면 사용할 수 있습니다.": {
    "en": "easime is selected as your input method. You can use it after you log in again.",
    "ja": "easime を入力メソッドとして選びました。再ログインすると使えます。",
    "zh-Hant": "已選用 easime 作為輸入法。重新登入後即可使用。",
    "zh-Hans": "已选用 easime 作为输入法。重新登录后即可使用。"
  },
  "easime의 설정이 모두 기본값으로 바뀝니다. 지금 설정 파일은 config.toml.bak으로 보관되며, 입력기 선택이나 다른 프로그램의 설정은 바뀌지 않습니다.": {
    "en": "All of easime's settings will be reset to their defaults. The current settings file is kept as config.toml.bak. Your input method selection and other programs' settings are not changed.",
    "ja": "easime の設定がすべて初期値に戻ります。現在の設定ファイルは config.toml.bak として保管され、入力メソッドの選択や他のプログラムの設定は変わりません。",
    "zh-Hant": "easime 的所有設定都會還原為預設值。目前的設定檔會保留為 config.toml.bak，輸入法的選擇和其他程式的設定不會改變。",
    "zh-Hans": "easime 的所有设置都会恢复为默认值。当前的设置文件会保留为 config.toml.bak，输入法的选择和其他程序的设置不会改变。"
  },
  "easime의 입력기 파일(easime.desktop)을 찾지 못해 입력기로 선택할 수 없습니다. easime가 제대로 설치되었는지 확인해 주세요.": {
    "en": "easime's input method file (easime.desktop) was not found, so it cannot be selected. Please check that easime is installed correctly.",
    "ja": "easime の入力メソッドファイル（easime.desktop）が見つからないため選べません。easime が正しくインストールされているか確認してください。",
    "zh-Hant": "找不到 easime 的輸入法檔案（easime.desktop），因此無法選用。請確認 easime 已正確安裝。",
    "zh-Hans": "找不到 easime 的输入法文件（easime.desktop），因此无法选用。请确认 easime 已正确安装。"
  },
  "中文:": {
    "en": "中文:",
    "ja": "中文:",
    "zh-Hant": "中文:",
    "zh-Hans": "中文:"
  },
  "日本語:": {
    "en": "日本語:",
    "ja": "日本語:",
    "zh-Hant": "日本語:",
    "zh-Hans": "日本語:"
  },
  "가상 키보드 설정을 easime를 고르기 전의 값(%1)으로 되돌립니다. 다시 로그인하면 적용됩니다.": {
    "en": "The virtual keyboard setting goes back to its value before easime was chosen (%1). It takes effect after you log in again.",
    "ja": "仮想キーボードの設定を、easime を選ぶ前の値（%1）に戻します。再ログインすると反映されます。",
    "zh-Hant": "虛擬鍵盤設定將還原為選用 easime 之前的值（%1）。重新登入後生效。",
    "zh-Hans": "虚拟键盘设置将还原为选用 easime 之前的值（%1）。重新登录后生效。"
  },
  "그 사이 다른 입력기가 선택되어 있어 되돌리지 않았습니다.": {
    "en": "Another input method was selected in the meantime, so nothing was changed back.",
    "ja": "その間に別の入力メソッドが選ばれていたため、元には戻しませんでした。",
    "zh-Hant": "期間已選用其他輸入法，因此未還原。",
    "zh-Hans": "期间已选用其他输入法，因此未还原。"
  },
  "글자 단위 (한 → 지움)": {
    "en": "Whole syllable (한 → erased)",
    "ja": "音節単位（한 → 消去）",
    "zh-Hant": "以字為單位（한 → 刪除）",
    "zh-Hans": "以字为单位（한 → 删除）"
  },
  "글자를 조합하는 중에만 적용됩니다. 이미 입력을 마친 글자는 앱의 Backspace 동작을 따릅니다.": {
    "en": "Applies only while a syllable is being composed. Characters you have already entered follow the application's own Backspace behavior.",
    "ja": "文字を組み立てている間だけ適用されます。入力が終わった文字は、アプリの Backspace の動作に従います。",
    "zh-Hant": "只在組字過程中套用。已經輸入完成的字，會依應用程式本身的 Backspace 行為處理。",
    "zh-Hans": "仅在组字过程中生效。已经输入完成的字，会按应用本身的 Backspace 行为处理。"
  },
  "기본값으로 되돌렸습니다.": {
    "en": "Reset to defaults.",
    "ja": "初期値に戻しました。",
    "zh-Hant": "已還原為預設值。",
    "zh-Hans": "已恢复为默认值。"
  },
  "기본값으로 되돌렸습니다. 이전 파일은 %1에 보관했습니다.": {
    "en": "Reset to defaults. The previous file was kept at %1.",
    "ja": "初期値に戻しました。以前のファイルは %1 に保管しました。",
    "zh-Hant": "已還原為預設值。先前的檔案已保留在 %1。",
    "zh-Hans": "已恢复为默认值。之前的文件已保留在 %1。"
  },
  "기본값으로 되돌릴까요?": {
    "en": "Reset to defaults?",
    "ja": "初期値に戻しますか？",
    "zh-Hant": "要還原為預設值嗎？",
    "zh-Hans": "要恢复为默认值吗？"
  },
  "다시 읽기": {
    "en": "Reload",
    "ja": "再読み込み",
    "zh-Hant": "重新讀取",
    "zh-Hans": "重新读取"
  },
  "단축키": {
    "en": "Shortcuts",
    "ja": "ショートカット",
    "zh-Hant": "快速鍵",
    "zh-Hans": "快捷键"
  },
  "두벌식 입력 · 조합 중 한 글자 한자 변환(시험 중)": {
    "en": "Dubeolsik typing · one-syllable Hanja conversion while composing (testing)",
    "ja": "ドゥボルシク入力 · 入力中の1文字ハンジャ変換（試験中）",
    "zh-Hant": "두벌식（Dubeolsik）輸入 · 組字時單字漢字（Hanja）轉換（測試中）",
    "zh-Hans": "두벌식（Dubeolsik）输入 · 组字时单字汉字（Hanja）转换（测试中）"
  },
  "둘 다 (현재 기본값)": {
    "en": "Both (current default)",
    "ja": "両方（現在の初期値）",
    "zh-Hant": "兩者皆可（目前預設）",
    "zh-Hans": "两者皆可（当前默认）"
  },
  "로그 파일:": {
    "en": "Log file:",
    "ja": "ログファイル:",
    "zh-Hant": "記錄檔：",
    "zh-Hans": "日志文件："
  },
  "로마자 → 가나 입력 · 단어 단위 한자 변환(시험 중)": {
    "en": "Romaji to kana typing · word-by-word kanji conversion (testing)",
    "ja": "ローマ字 → かな入力 · 単語単位の漢字変換（試験中）",
    "zh-Hant": "羅馬字 → 假名輸入 · 逐詞漢字轉換（測試中）",
    "zh-Hans": "罗马字 → 假名输入 · 逐词汉字转换（测试中）"
  },
  "모양": {
    "en": "Appearance",
    "ja": "外観",
    "zh-Hant": "外觀",
    "zh-Hans": "外观"
  },
  "바꾼 내용은 바로 설정 파일에 저장되고, 실행 중인 easime가 곧 다시 읽습니다. 다시 시작할 필요는 없습니다.": {
    "en": "Changes are saved to the settings file right away, and the running easime will read them again shortly. There is no need to restart.",
    "ja": "変更はすぐに設定ファイルへ保存され、実行中の easime がまもなく読み直します。再起動は不要です。",
    "zh-Hant": "變更會立即儲存到設定檔，執行中的 easime 稍後會重新讀取。不需要重新啟動。",
    "zh-Hans": "更改会立即保存到设置文件，正在运行的 easime 稍后会重新读取。无需重启。"
  },
  "사전 파일 %1개를 모두 읽지 못해 일본어를 켜도 가나만 후보로 나옵니다. 로그 파일에서 이유를 확인하고 easime 패키지를 다시 설치해 주세요.": {
    "en": "None of the %1 dictionary file(s) could be read, so even with Japanese on only kana are offered. See the log file for why, and reinstall the easime package.",
    "ja": "辞書ファイル %1 個をすべて読み込めないため、日本語をオンにしても候補は仮名だけです。ログファイルで理由を確認し、easime パッケージを再インストールしてください。",
    "zh-Hant": "%1 個詞典檔案全部無法讀取，因此即使開啟日文，候選也只有假名。請在記錄檔查看原因，並重新安裝 easime 套件。",
    "zh-Hans": "%1 个词典文件全部无法读取，因此即使开启日文，候选也只有假名。请在日志文件中查看原因，并重新安装 easime 软件包。"
  },
  "상태 표시:": {
    "en": "Indicator:",
    "ja": "状態表示:",
    "zh-Hant": "狀態顯示：",
    "zh-Hans": "状态显示："
  },
  "설정 초기화:": {
    "en": "Reset settings:",
    "ja": "設定の初期化:",
    "zh-Hant": "重設設定：",
    "zh-Hans": "重置设置："
  },
  "설정 파일:": {
    "en": "Settings file:",
    "ja": "設定ファイル:",
    "zh-Hant": "設定檔：",
    "zh-Hans": "设置文件："
  },
  "설정 파일을 다시 읽었습니다.": {
    "en": "The settings file was reloaded.",
    "ja": "設定ファイルを再読み込みしました。",
    "zh-Hant": "已重新讀取設定檔。",
    "zh-Hans": "已重新读取设置文件。"
  },
  "설정 파일을 읽을 수 없어 저장하지 않았습니다.": {
    "en": "The settings file cannot be read, so nothing was saved.",
    "ja": "設定ファイルを読めないため、保存しませんでした。",
    "zh-Hant": "無法讀取設定檔，因此未儲存。",
    "zh-Hans": "无法读取设置文件，因此未保存。"
  },
  "설정 파일을 읽지 못해 기본값을 보여 드리고 있습니다. 파일을 직접 고친 뒤 '다시 읽기'를 누르거나, '일반'에서 '기본값으로 되돌리기'를 눌러 새로 시작하세요. 읽을 수 없는 동안에는 파일을 지우지 않도록 변경을 저장하지 않습니다.": {
    "en": "The settings file could not be read, so the defaults are shown. Fix the file by hand and press \"Reload\", or press \"Reset to defaults\" under \"General\" to start over. While the file cannot be read, changes are not saved, so the file is never erased.",
    "ja": "設定ファイルを読めないため、初期値を表示しています。ファイルを直接直してから「再読み込み」を押すか、「全般」の「初期値に戻す」で最初からやり直してください。読めない間は、ファイルを消してしまわないよう変更を保存しません。",
    "zh-Hant": "無法讀取設定檔，目前顯示的是預設值。請自行修正檔案後按「重新讀取」，或在「一般」中按「還原為預設值」重新開始。無法讀取檔案時，為避免檔案被清除，不會儲存變更。",
    "zh-Hans": "无法读取设置文件，当前显示的是默认值。请自行修改文件后点击“重新读取”，或在“常规”中点击“恢复为默认值”重新开始。无法读取文件时，为避免文件被清除，不会保存更改。"
  },
  "쓰는 언어만 켜 두세요. 어느 언어도 꼭 켜야 하는 것은 아닙니다. 아래 순서는 Shift를 누른 채 전환 키를 누르거나 순환을 고른 경우에 전환되는 순서입니다. 켠 언어는 열려 있는 모든 창에 똑같이 적용됩니다.": {
    "en": "Turn on only the languages you use. No language is required. The order below is the order you move through with Shift and the switch key, or with the switch key alone if you choose to cycle. The languages you turn on apply to every open window.",
    "ja": "使う言語だけをオンにしてください。どの言語も必ずオンにする必要はありません。下の順序は、Shiftを押しながら切り替えキーを押したとき、または順番に切り替えを選んだときに切り替わる順序です。オンにした言語は、開いているすべてのウィンドウに同じように適用されます。",
    "zh-Hant": "只需開啟您會使用的語言。不一定要開啟任何語言。下列順序是按住 Shift 再按切換鍵，或選擇循環時的切換順序。開啟的語言會同樣套用到所有開啟的視窗。",
    "zh-Hans": "只需打开您要使用的语言。不一定要打开任何语言。下列顺序是按住 Shift 再按切换键，或选择循环时的切换顺序。打开的语言会同样应用到所有已打开的窗口。"
  },
  "아직 직접 고르지 않아 시스템 언어에 맞춰져 있습니다. 직접 바꾸면 그 선택이 저장됩니다.": {
    "en": "You have not chosen yet, so this follows your system language. Once you change it, your choice is kept.",
    "ja": "まだ選んでいないため、システムの言語に合わせています。変更すると、その選択が保存されます。",
    "zh-Hant": "尚未自行選擇，目前依系統語言設定。變更後會儲存您的選擇。",
    "zh-Hans": "尚未自行选择，目前按系统语言设置。更改后会保存您的选择。"
  },
  "알 수 없는 값이라 적용하지 않았습니다.": {
    "en": "Unknown value, so it was not applied.",
    "ja": "不明な値のため、適用しませんでした。",
    "zh-Hant": "未知的值，因此未套用。",
    "zh-Hans": "未知的值，因此未应用。"
  },
  "언어": {
    "en": "Languages",
    "ja": "言語",
    "zh-Hant": "語言",
    "zh-Hans": "语言"
  },
  "언어 전환 방식:": {
    "en": "How the switch key works:",
    "ja": "切り替えキーの動作:",
    "zh-Hant": "切換鍵的運作方式：",
    "zh-Hans": "切换键的工作方式："
  },
  "영어와 마지막 언어 사이를 오가기 (기본값)": {
    "en": "English and the last language (default)",
    "ja": "英語と直前に使った言語を行き来する(既定)",
    "zh-Hant": "在英文與上次使用的語言之間切換（預設）",
    "zh-Hans": "在英文与上次使用的语言之间切换（默认）"
  },
  "순서대로 순환": {
    "en": "Cycle through the languages in order",
    "ja": "言語を順番に切り替える",
    "zh-Hant": "依序循環切換語言",
    "zh-Hans": "依次循环切换语言"
  },
  "전환 키를 한 번 누르면 영어와 마지막으로 쓴 언어 사이를 오갑니다. 한국어와 영어를 섞어 쓸 때 늘 한 번이면 됩니다. Shift를 누른 채 전환 키를 누르면 다음 언어로 갑니다. 순환을 고르면 전환 키가 영어, 한국어, 일본어 순서로 한 바퀴씩 돕니다. 켠 언어가 영어와 하나뿐이면 두 방식이 같습니다.": {
    "en": "Pressing the switch key once goes between English and the language you used last, so mixing Korean and English always takes one press. Hold Shift with the switch key to go to the next language. If you choose to cycle, the switch key goes round English, Korean, Japanese in turn. With only English and one other language on, both ways are the same.",
    "ja": "切り替えキーを1回押すと、英語と直前に使った言語を行き来します。韓国語と英語を混ぜて入力するときは常に1回で済みます。Shiftを押しながら切り替えキーを押すと次の言語に進みます。順番に切り替えを選ぶと、英語、韓国語、日本語の順に一巡します。オンの言語が英語と1つだけなら、どちらも同じです。",
    "zh-Hant": "按一次切換鍵，會在英文與上次使用的語言之間切換，混用韓文與英文時永遠只需按一次。按住 Shift 再按切換鍵，則會切到下一個語言。若選擇循環，切換鍵會依英文、韓文、日文的順序輪流切換。若只開啟英文與一種語言，兩種方式相同。",
    "zh-Hans": "按一次切换键，会在英文与上次使用的语言之间切换，混用韩文与英文时始终只需按一次。按住 Shift 再按切换键，则会切到下一个语言。若选择循环，切换键会按英文、韩文、日文的顺序轮流切换。若只开启英文与一种语言，两种方式相同。"
  },
  "언어 전환 키:": {
    "en": "Language switch key:",
    "ja": "言語切り替えキー:",
    "zh-Hant": "語言切換鍵：",
    "zh-Hans": "语言切换键："
  },
  "언어 화면 열기": {
    "en": "Open the Languages page",
    "ja": "言語ページを開く",
    "zh-Hant": "開啟語言頁面",
    "zh-Hans": "打开语言页面"
  },
  "언어를 바꿀 때 커서 옆에 상자로 알려 주기": {
    "en": "Show a box next to the cursor when the language changes",
    "ja": "言語を切り替えるときにカーソルの横に四角で知らせる",
    "zh-Hant": "切換語言時，在游標旁以方塊提示",
    "zh-Hans": "切换语言时，在光标旁用方框提示"
  },
  "영어": {
    "en": "English",
    "ja": "英語",
    "zh-Hant": "英文",
    "zh-Hans": "英文"
  },
  "오른쪽 Alt": {
    "en": "Right Alt",
    "ja": "右 Alt",
    "zh-Hant": "右 Alt",
    "zh-Hans": "右 Alt"
  },
  "이 설정 창의 번역은 초안이며 원어민 검토를 거치지 않았습니다.": {
    "en": "This translation of the settings window is a draft and has not been reviewed by a native speaker.",
    "ja": "この設定ウィンドウの翻訳は草案で、ネイティブスピーカーによる確認を受けていません。",
    "zh-Hant": "此設定視窗的翻譯為草稿，尚未經過母語人士審閱。",
    "zh-Hans": "此设置窗口的翻译为草稿，尚未经过母语人士审阅。"
  },
  "이전 입력기로 되돌렸습니다. 다시 로그인하면 적용됩니다.": {
    "en": "Went back to the previous input method. It takes effect after you log in again.",
    "ja": "前の入力メソッドに戻しました。再ログインすると反映されます。",
    "zh-Hant": "已還原為先前的輸入法。重新登入後生效。",
    "zh-Hans": "已还原为之前的输入法。重新登录后生效。"
  },
  "이전 입력기로 되돌리기…": {
    "en": "Go back to the previous input method…",
    "ja": "前の入力メソッドに戻す…",
    "zh-Hant": "還原為先前的輸入法…",
    "zh-Hans": "还原为之前的输入法…"
  },
  "이전 입력기로 되돌릴까요?": {
    "en": "Go back to the previous input method?",
    "ja": "前の入力メソッドに戻しますか？",
    "zh-Hant": "要還原為先前的輸入法嗎？",
    "zh-Hans": "要还原为之前的输入法吗？"
  },
  "일반": {
    "en": "General",
    "ja": "全般",
    "zh-Hant": "一般",
    "zh-Hans": "常规"
  },
  "일본어 사전:": {
    "en": "Japanese dictionary:",
    "ja": "日本語辞書:",
    "zh-Hant": "日文詞典：",
    "zh-Hans": "日文词典："
  },
  "읽지 못한 사전 파일이 %1개 있습니다. 나머지로 변환하며, 자세한 이유는 로그 파일에 있습니다.": {
    "en": "%1 dictionary file(s) could not be read. Conversion uses the rest; the log file says why.",
    "ja": "読み込めない辞書ファイルが %1 個あります。残りで変換します。詳しい理由はログファイルにあります。",
    "zh-Hant": "有 %1 個詞典檔案無法讀取。將使用其餘檔案轉換，原因請見記錄檔。",
    "zh-Hans": "有 %1 个词典文件无法读取。将使用其余文件转换，原因请见日志文件。"
  },
  "입력기로 사용하기…": {
    "en": "Use as input method…",
    "ja": "入力メソッドとして使う…",
    "zh-Hant": "設為輸入法…",
    "zh-Hans": "设为输入法…"
  },
  "입력창을 누르거나 창을 옮길 때는 표시하지 않고, 사용자가 언어를 바꿀 때만 잠깐 나타납니다.": {
    "en": "It is not shown when you click an input field or move between windows; it appears briefly only when you switch the language.",
    "ja": "入力欄をクリックしたりウィンドウを移動したりしたときは表示せず、言語を切り替えたときだけ短く表示されます。",
    "zh-Hant": "點選輸入欄或切換視窗時不會顯示，只有在使用者切換語言時才會短暫出現。",
    "zh-Hans": "点击输入框或切换窗口时不会显示，只有在用户切换语言时才会短暂出现。"
  },
  "있음 (파일 %1개). 단어 단위로 한자를 고를 수 있습니다.": {
    "en": "Found (%1 files). You can pick kanji word by word.",
    "ja": "見つかりました（ファイル %1 個）。単語ごとに漢字を選べます。",
    "zh-Hant": "已找到（%1 個檔案）。可逐詞選擇漢字。",
    "zh-Hans": "已找到（%1 个文件）。可逐词选择汉字。"
  },
  "자모 단위 (한 → 하 → ㅎ)": {
    "en": "One jamo at a time (한 → 하 → ㅎ)",
    "ja": "字母（ジャモ）単位（한 → 하 → ㅎ）",
    "zh-Hant": "以字母（子音／母音）為單位（한 → 하 → ㅎ）",
    "zh-Hans": "以字母（辅音/元音）为单位（한 → 하 → ㅎ）"
  },
  "저장하지 못했습니다. 변경하기 전 값을 그대로 보여 드립니다.": {
    "en": "Could not save. The values from before the change are shown.",
    "ja": "保存できませんでした。変更前の値をそのまま表示しています。",
    "zh-Hant": "無法儲存。目前顯示的是變更前的值。",
    "zh-Hans": "无法保存。当前显示的是更改前的值。"
  },
  "저장했습니다. 실행 중인 easime에 곧 반영됩니다.": {
    "en": "Saved. The running easime will pick it up shortly.",
    "ja": "保存しました。実行中の easime にまもなく反映されます。",
    "zh-Hant": "已儲存。執行中的 easime 稍後就會套用。",
    "zh-Hans": "已保存。正在运行的 easime 稍后就会应用。"
  },
  "전환 순서: %1": {
    "en": "Switching order: %1",
    "ja": "切り替え順: %1",
    "zh-Hant": "切換順序：%1",
    "zh-Hans": "切换顺序：%1"
  },
  "지원 상태": {
    "en": "Support status",
    "ja": "対応状況",
    "zh-Hant": "支援狀態",
    "zh-Hans": "支持状态"
  },
  "직접 고쳤다면:": {
    "en": "If you edited it by hand:",
    "ja": "直接編集した場合:",
    "zh-Hant": "若自行修改過：",
    "zh-Hans": "如果自行修改过："
  },
  "찾지 못했습니다. 일본어를 켜도 가나만 후보로 나옵니다. easime 패키지를 다시 설치하거나 사전 파일을 아래 폴더 중 한 곳에 두세요:\n%1": {
    "en": "Not found. Even with Japanese on, only kana are offered as candidates. Reinstall the easime package, or put a dictionary file in one of these folders:\n%1",
    "ja": "見つかりません。日本語をオンにしても候補は仮名だけです。easime パッケージを再インストールするか、辞書ファイルを次のいずれかのフォルダーに置いてください:\n%1",
    "zh-Hant": "找不到。即使開啟日文，候選也只有假名。請重新安裝 easime 套件，或將詞典檔案放在下列其中一個資料夾：\n%1",
    "zh-Hans": "找不到。即使开启日文，候选也只有假名。请重新安装 easime 软件包，或将词典文件放在下列文件夹之一：\n%1"
  },
  "처음부터 다시": {
    "en": "Start over",
    "ja": "最初からやり直す",
    "zh-Hant": "從頭開始",
    "zh-Hans": "从头开始"
  },
  "켜진 언어가 없어 영어로만 입력합니다.": {
    "en": "No language is turned on, so you can only type in English.",
    "ja": "オンの言語がないため、英語でのみ入力できます。",
    "zh-Hant": "沒有開啟任何語言，因此只能輸入英文。",
    "zh-Hans": "没有打开任何语言，因此只能输入英文。"
  },
  "폴더 열기": {
    "en": "Open folder",
    "ja": "フォルダーを開く",
    "zh-Hant": "開啟資料夾",
    "zh-Hans": "打开文件夹"
  },
  "표시 시간:": {
    "en": "Display time:",
    "ja": "表示時間:",
    "zh-Hant": "顯示時間：",
    "zh-Hans": "显示时间："
  },
  "한/영 키": {
    "en": "Hangul key (한/영)",
    "ja": "ハングルキー（한/영）",
    "zh-Hant": "韓/英鍵（한/영）",
    "zh-Hans": "韩/英键（한/영）"
  },
  "한/영 키는 누르는 즉시 전환합니다. 오른쪽 Alt는 다른 키를 누르지 않고 눌렀다 뗄 때만 전환하므로, Alt와 다른 키를 함께 누르는 단축키는 그대로 쓸 수 있습니다.": {
    "en": "The Hangul key switches as soon as you press it. Right Alt switches only when you press and release it without pressing another key, so shortcuts that combine Alt with another key keep working.",
    "ja": "ハングルキーは押した瞬間に切り替わります。右 Alt は、他のキーを押さずに押して離したときだけ切り替わるので、Alt と他のキーを組み合わせるショートカットはそのまま使えます。",
    "zh-Hant": "韓/英鍵在按下的瞬間就會切換。右 Alt 只在不按其他鍵、單獨按下再放開時才切換，因此 Alt 搭配其他按鍵的快速鍵仍可照常使用。",
    "zh-Hans": "韩/英键在按下的瞬间就会切换。右 Alt 只在不按其他键、单独按下再松开时才切换，因此 Alt 与其他按键组合的快捷键仍可照常使用。"
  },
  "한국어": {
    "en": "Korean (한국어)",
    "ja": "韓国語 (한국어)",
    "zh-Hant": "韓語 (한국어)",
    "zh-Hans": "韩语 (한국어)"
  },
  "한국어:": {
    "en": "한국어:",
    "ja": "한국어:",
    "zh-Hant": "한국어:",
    "zh-Hans": "한국어:"
  },
  "홈 폴더를 찾지 못해 설정을 저장할 수 없습니다.": {
    "en": "The home folder could not be found, so settings cannot be saved.",
    "ja": "ホームフォルダーが見つからないため、設定を保存できません。",
    "zh-Hant": "找不到家目錄（Home 資料夾），無法儲存設定。",
    "zh-Hans": "找不到主文件夹（Home），无法保存设置。"
  },
  "홈 폴더를 찾지 못해 저장하지 못했습니다.": {
    "en": "The home folder could not be found, so nothing was saved.",
    "ja": "ホームフォルダーが見つからないため、保存できませんでした。",
    "zh-Hant": "找不到家目錄（Home 資料夾），因此無法儲存。",
    "zh-Hans": "找不到主文件夹（Home），因此无法保存。"
  },
  "%1: 전환 순서 뒤로": {
    "en": "Move %1 later in the switching order",
    "ja": "%1 の切り替え順を後ろに移動",
    "zh-Hant": "將 %1 的切換順序往後移",
    "zh-Hans": "将 %1 的切换顺序往后移"
  },
  "%1: 전환 순서 앞으로": {
    "en": "Move %1 earlier in the switching order",
    "ja": "%1 の切り替え順を前に移動",
    "zh-Hant": "將 %1 的切換順序往前移",
    "zh-Hans": "将 %1 的切换顺序往前移"
  },
  "초": {
    "en": "seconds",
    "ja": "秒",
    "zh-Hant": "秒",
    "zh-Hans": "秒"
  },
  "표시 시간 (초)": {
    "en": "Display duration (seconds)",
    "ja": "表示時間（秒）",
    "zh-Hant": "顯示時間（秒）",
    "zh-Hans": "显示时间（秒）"
  },
  "표시 시간 줄이기": {
    "en": "Decrease display duration",
    "ja": "表示時間を短くする",
    "zh-Hant": "縮短顯示時間",
    "zh-Hans": "缩短显示时间"
  },
  "표시 시간 늘리기": {
    "en": "Increase display duration",
    "ja": "表示時間を長くする",
    "zh-Hant": "延長顯示時間",
    "zh-Hans": "延长显示时间"
  },
  "확인": {
    "en": "OK",
    "ja": "OK",
    "zh-Hant": "確定",
    "zh-Hans": "确定"
  },
  "취소": {
    "en": "Cancel",
    "ja": "キャンセル",
    "zh-Hant": "取消",
    "zh-Hans": "取消"
  },
  "한국어 글꼴이 없어 상태 박스를 KO로 표시합니다. 한글 글꼴(예: Noto Sans CJK KR)을 설치하면 '한'으로 표시됩니다.": {
    "en": "No Korean font is installed, so the indicator box shows KO. Install a Korean font (for example, Noto Sans CJK KR) to display '한'.",
    "ja": "韓国語フォントが見つからないため、状態ボックスに KO と表示します。韓国語フォント（例: Noto Sans CJK KR）をインストールすると「한」と表示されます。",
    "zh-Hant": "找不到韓文字型，狀態顯示方塊會顯示 KO。安裝韓文字型（例如 Noto Sans CJK KR）後即可顯示「한」。",
    "zh-Hans": "找不到韩文字体，状态框会显示 KO。安装韩文字体（例如 Noto Sans CJK KR）后即可显示「한」。"
  },
  "日本語 글꼴이 없어 상태 박스를 JA로 표시합니다. 일본어 글꼴(예: Noto Sans CJK JP)을 설치하면 'あ'로 표시됩니다.": {
    "en": "No Japanese font is installed, so the indicator box shows JA. Install a Japanese font (for example, Noto Sans CJK JP) to display 'あ'.",
    "ja": "日本語フォントが見つからないため、状態ボックスに JA と表示します。日本語フォント（例: Noto Sans CJK JP）をインストールすると「あ」と表示されます。",
    "zh-Hant": "找不到日文字型，狀態顯示方塊會顯示 JA。安裝日文字型（例如 Noto Sans CJK JP）後即可顯示「あ」。",
    "zh-Hans": "找不到日文字体，状态框会显示 JA。安装日文字体（例如 Noto Sans CJK JP）后即可显示「あ」。"
  },
  "日本語": {
    "en": "日本語",
    "ja": "日本語",
    "zh-Hant": "日本語",
    "zh-Hans": "日本語"
  },
  "변환 학습:": {
    "en": "Conversion learning:",
    "ja": "変換学習:",
    "zh-Hant": "轉換學習：",
    "zh-Hans": "转换学习："
  },
  "마지막으로 고른 후보를 첫 후보로 기억하기": {
    "en": "Remember the last chosen candidate first",
    "ja": "最後に選んだ候補を先頭に記憶する",
    "zh-Hant": "將上次選取的候選記在第一位",
    "zh-Hans": "将上次选择的候选记在第一位"
  },
  "같은 읽기에서 마지막으로 고른 후보만 이 기기에 저장합니다. 외부로 전송하지 않습니다.": {
    "en": "Only the last chosen candidate for each reading is stored on this device. Nothing is sent externally.",
    "ja": "同じ読みで最後に選んだ候補のみをこの端末に保存します。外部には送信しません。",
    "zh-Hant": "僅在此裝置上儲存相同讀音中上次選取的候選，不會傳送至外部。",
    "zh-Hans": "仅在此设备上保存相同读音中上次选择的候选，不会发送至外部。"
  },
  "학습 기록:": {
    "en": "Learning history:",
    "ja": "学習履歴:",
    "zh-Hant": "學習記錄：",
    "zh-Hans": "学习记录："
  },
  "기록 지우기": {
    "en": "Clear history",
    "ja": "履歴を消去",
    "zh-Hant": "清除記錄",
    "zh-Hans": "清除记录"
  },
  "일본어 학습 기록을 지울까요?": {
    "en": "Clear Japanese learning history?",
    "ja": "日本語の学習履歴を消去しますか？",
    "zh-Hant": "要清除日語學習記錄嗎？",
    "zh-Hans": "要清除日语学习记录吗？"
  },
  "이 기기에 저장된 일본어 후보 학습 기록을 삭제합니다. 설정 파일과 사전은 바뀌지 않습니다.": {
    "en": "This deletes the Japanese candidate learning history stored on this device. Your settings file and dictionary are unchanged.",
    "ja": "この端末に保存されている日本語の候補学習履歴を削除します。設定ファイルと辞書は変更されません。",
    "zh-Hant": "將刪除此裝置上儲存的日語候選學習記錄。設定檔與詞典不會變更。",
    "zh-Hans": "将删除此设备上保存的日语候选学习记录。配置文件与词典不会更改。"
  },
  "일본어 학습 기록을 지웠습니다.": {
    "en": "Japanese learning history cleared.",
    "ja": "日本語の学習履歴を消去しました。",
    "zh-Hant": "已清除日語學習記錄。",
    "zh-Hans": "已清除日语学习记录。"
  },
  "지울 일본어 학습 기록이 없습니다.": {
    "en": "There is no Japanese learning history to clear.",
    "ja": "消去する日本語の学習履歴はありません。",
    "zh-Hant": "沒有可清除的日語學習記錄。",
    "zh-Hans": "没有可清除的日语学习记录。"
  },
  "클립보드 기록": {
    "en": "Clipboard history",
    "ja": "クリップボード履歴",
    "zh-Hant": "剪貼簿紀錄",
    "zh-Hans": "剪贴板记录"
  },
  "기록 사용:": {
    "en": "Keep history:",
    "ja": "履歴を保持:",
    "zh-Hant": "保留紀錄：",
    "zh-Hans": "保留记录："
  },
  "복사한 텍스트를 메모리에 보관하기 (Super+V)": {
    "en": "Keep copied text in memory (Super+V)",
    "ja": "コピーしたテキストをメモリに保持する (Super+V)",
    "zh-Hant": "將複製的文字保存在記憶體中（Super+V）",
    "zh-Hans": "将复制的文本保存在内存中（Super+V）"
  },
  "디스크나 이미지에는 저장하지 않으며 비밀번호 관리자 표시가 붙은 항목은 제외합니다(모든 민감정보 제외를 보장하지는 않습니다). Plasma Klipper의 Meta+V 단축키와 겹칠 수 있으며 단축키는 자동으로 바꾸지 않습니다.": {
    "en": "Nothing is saved to disk and images are skipped. Entries marked by password managers are excluded (this cannot guarantee every secret is excluded). Super+V may conflict with Plasma Klipper's Meta+V shortcut; shortcuts are never changed automatically.",
    "ja": "ディスクには保存せず、画像は対象外です。パスワードマネージャーの印が付いた項目は除外します(すべての機密情報の除外を保証するものではありません)。Plasma KlipperのMeta+Vショートカットと競合する可能性がありますが、ショートカットは自動で変更しません。",
    "zh-Hant": "不會儲存至磁碟，亦不記錄圖片。標記為密碼管理器的項目會被排除（無法保證排除所有敏感資訊）。Super+V 可能與 Plasma Klipper 的 Meta+V 快捷鍵衝突，但不會自動變更快捷鍵。",
    "zh-Hans": "不会保存到磁盘，也不记录图片。标记为密码管理器的项目会被排除（无法保证排除所有敏感信息）。Super+V 可能与 Plasma Klipper 的 Meta+V 快捷键冲突，但不会自动更改快捷键。"
  },
  "한자/기호 변환:": {
    "en": "Hanja / symbols:",
    "ja": "漢字 / 記号変換:",
    "zh-Hant": "漢字 / 符號轉換：",
    "zh-Hans": "汉字 / 符号转换："
  },
  "오른쪽 Ctrl을 혼자 눌렀다 떼면 한자/기호 후보 열기": {
    "en": "Tap right Ctrl alone to open Hanja/symbol candidates",
    "ja": "右Ctrlキーの単独タップで漢字/記号候補を開く",
    "zh-Hant": "單獨輕按右 Ctrl 鍵開啟漢字/符號候選",
    "zh-Hans": "单独轻按右 Ctrl 键打开汉字/符号候选"
  },
  "오른쪽 Ctrl과 다른 키를 함께 누르는 단축키는 그대로 동작합니다.": {
    "en": "Shortcuts combining right Ctrl with other keys continue to work normally.",
    "ja": "右Ctrlと他のキーを組み合わせるショートカットはそのまま動作します。",
    "zh-Hant": "右 Ctrl 搭配其他按鍵的快捷鍵仍會照常運作。",
    "zh-Hans": "右 Ctrl 搭配其他按键的快捷键仍会照常工作。"
  },
  "고급 설정": {
    "en": "Advanced settings",
    "ja": "詳細設定",
    "zh-Hant": "進階設定",
    "zh-Hans": "高级设置"
  },
  "표시 언어:": {
    "en": "Display language:",
    "ja": "表示言語:",
    "zh-Hant": "顯示語言：",
    "zh-Hans": "显示语言："
  },
  "시스템 언어 따르기 (기본값)": {
    "en": "Follow system language (default)",
    "ja": "システムの言語に従う（初期値）",
    "zh-Hant": "跟隨系統語言（預設）",
    "zh-Hans": "跟随系统语言（默认）"
  },
  "설정한 언어로 이 창을 바로 표시합니다.": {
    "en": "This window updates right away to the language you choose.",
    "ja": "選んだ言語でこのウィンドウをすぐに表示します。",
    "zh-Hant": "此視窗會立即以您選擇的語言顯示。",
    "zh-Hans": "此窗口会立即以您选择的语言显示。"
  },
  "최대 보관 개수:": {
    "en": "Maximum items:",
    "ja": "最大保持件数:",
    "zh-Hant": "最大保留數量：",
    "zh-Hans": "最大保留数量："
  },
  "비밀번호 제외:": {
    "en": "Exclude passwords:",
    "ja": "パスワード除外:",
    "zh-Hant": "排除密碼：",
    "zh-Hans": "排除密码："
  },
  "비밀번호 관리자가 표시한 항목 제외하기": {
    "en": "Skip entries marked by password managers",
    "ja": "パスワードマネージャーが印を付けた項目を除外する",
    "zh-Hant": "略過密碼管理器標記的項目",
    "zh-Hans": "跳过密码管理器标记的项目"
  },
  "설정 백업 및 복원": {
    "en": "Backup and restore settings",
    "ja": "設定のバックアップと復元",
    "zh-Hant": "備份與還原設定",
    "zh-Hans": "备份与还原设置"
  },
  "백업 파일:": {
    "en": "Backup file:",
    "ja": "バックアップファイル:",
    "zh-Hant": "備份檔案：",
    "zh-Hans": "备份文件："
  },
  "설정 내보내기": {
    "en": "Export settings",
    "ja": "設定をエクスポート",
    "zh-Hant": "匯出設定",
    "zh-Hans": "导出设置"
  },
  "설정 가져오기…": {
    "en": "Import settings…",
    "ja": "設定をインポート…",
    "zh-Hant": "匯入設定…",
    "zh-Hans": "导入设置…"
  },
  "설정을 %1에 내보냈습니다.": {
    "en": "Settings exported to %1.",
    "ja": "設定を %1 にエクスポートしました。",
    "zh-Hant": "已將設定匯出至 %1。",
    "zh-Hans": "已将设置导出至 %1。"
  },
  "설정을 가져올까요?": {
    "en": "Import settings?",
    "ja": "設定をインポートしますか？",
    "zh-Hant": "要匯入設定嗎？",
    "zh-Hans": "要导入设置吗？"
  },
  "선택한 파일의 설정으로 바꿉니다. 지금 설정 파일은 config.toml.bak으로 보관됩니다.": {
    "en": "Replace your settings with the selected file. The current settings file is kept as config.toml.bak.",
    "ja": "選んだファイルの内容で設定を置き換えます。現在の設定ファイルは config.toml.bak として保管されます。",
    "zh-Hant": "將以所選檔案的設定取代目前設定。目前的設定檔會保留為 config.toml.bak。",
    "zh-Hans": "将以所选文件的设置替换当前设置。当前的设置文件会保留为 config.toml.bak。"
  },
  "설정을 가져왔습니다.": {
    "en": "Settings imported.",
    "ja": "設定をインポートしました。",
    "zh-Hant": "已匯入設定。",
    "zh-Hans": "已导入设置。"
  },
  "설정을 가져왔습니다. 이전 파일은 %1에 보관했습니다.": {
    "en": "Settings imported. The previous file was kept at %1.",
    "ja": "設定をインポートしました。以前のファイルは %1 に保管しました。",
    "zh-Hant": "已匯入設定。先前的檔案已保留在 %1。",
    "zh-Hans": "已导入设置。之前的文件已保留在 %1。"
  },
  "진단 로그": {
    "en": "Diagnostic logging",
    "ja": "診断ログ",
    "zh-Hant": "診斷記錄",
    "zh-Hans": "诊断日志"
  },
  "키 이벤트 로그:": {
    "en": "Key event log:",
    "ja": "キーイベントログ:",
    "zh-Hant": "按鍵事件記錄：",
    "zh-Hans": "按键事件日志："
  },
  "로그 파일에 키 입력 흐름 기록하기": {
    "en": "Record key event flow in the log file",
    "ja": "キー入力の流れをログファイルに記録する",
    "zh-Hant": "在記錄檔中記錄按鍵輸入流程",
    "zh-Hans": "在日志文件中记录按键输入流程"
  },
  "문제 해결용입니다. 입력한 글자나 키 조합이 로그 파일에 남을 수 있으니 평소에는 꺼 두세요.": {
    "en": "For troubleshooting only. Typed characters and key combinations may appear in the log file, so keep this off during normal use.",
    "ja": "問題解決用です。入力した文字やキー操作がログファイルに残る場合があるため、普段はオフにしてください。",
    "zh-Hant": "僅供排解問題使用。輸入的文字或按鍵組合可能會留在記錄檔中，平時請保持關閉。",
    "zh-Hans": "仅供排查问题使用。输入的文字或按键组合可能会留在日志文件中，平时请保持关闭。"
  },
  "시작 언어:": {
    "en": "Initial language:",
    "ja": "起動時の言語:",
    "zh-Hant": "啟動語言：",
    "zh-Hans": "启动语言："
  },
  "처음 켠 언어 (기본값)": {
    "en": "First enabled language (default)",
    "ja": "最初に有効な言語（初期値）",
    "zh-Hant": "第一個啟用的語言（預設）",
    "zh-Hans": "第一个启用的语言（默认）"
  },
  "항상 영어로 시작": {
    "en": "Always start in English",
    "ja": "常に英語で開始",
    "zh-Hant": "一律以英文啟動",
    "zh-Hans": "始终以英文启动"
  },
  "입력기가 처음 시작할 때의 언어입니다. '처음 켠 언어'는 위 목록의 첫 번째 언어로 시작합니다.": {
    "en": "The language active when the input method starts. 'First enabled language' starts with the first language in the list above.",
    "ja": "入力メソッド起動時の言語です。「最初に有効な言語」は上の一覧の先頭の言語で開始します。",
    "zh-Hant": "輸入法剛啟動時的語言。「第一個啟用的語言」會以上方清單中的第一個語言啟動。",
    "zh-Hans": "输入法刚启动时的语言。“第一个启用的语言”会以上方列表中的第一个语言启动。"
  },
  "창 간 언어 공유:": {
    "en": "Share language across windows:",
    "ja": "ウィンドウ間で言語を共有:",
    "zh-Hant": "跨視窗共享語言：",
    "zh-Hans": "跨窗口共享语言："
  },
  "모든 앱에서 같은 입력 언어 유지하기": {
    "en": "Keep the same input language across all apps",
    "ja": "すべてのアプリで同じ入力言語を保つ",
    "zh-Hant": "在所有應用程式中維持相同的輸入語言",
    "zh-Hans": "在所有应用中保持相同的输入语言"
  },
  "끄면 앱이나 창마다 다른 입력 언어를 유지할 수 있습니다.": {
    "en": "When off, each app or window can keep its own input language.",
    "ja": "オフにすると、アプリやウィンドウごとに別の入力言語を保てます。",
    "zh-Hant": "關閉後，每個應用程式或視窗可維持各自的輸入語言。",
    "zh-Hans": "关闭后，每个应用或窗口可以保持各自的输入语言。"
  },
  "입력 테스트:": {
    "en": "Typing test:",
    "ja": "入力テスト:",
    "zh-Hant": "輸入測試：",
    "zh-Hans": "输入测试："
  },
  "여기에 직접 입력해 단축키와 전환을 확인해 보세요": {
    "en": "Type here to test your shortcuts and language switching",
    "ja": "ここに入力してショートカットや言語切替を確認できます",
    "zh-Hant": "請在此直接輸入以測試快速鍵與語言切換",
    "zh-Hans": "请在此直接输入以测试快捷键和语言切换"
  },
  "추가 언어 전환 키:": {
    "en": "Extra switch keys:",
    "ja": "追加の言語切替キー:",
    "zh-Hant": "額外語言切換鍵：",
    "zh-Hans": "额外语言切换键："
  },
  "Shift+Space로 언어 전환하기": {
    "en": "Switch language with Shift+Space",
    "ja": "Shift+Space で言語を切り替える",
    "zh-Hant": "使用 Shift+Space 切換語言",
    "zh-Hans": "使用 Shift+Space 切换语言"
  },
  "Ctrl+Space로 언어 전환하기": {
    "en": "Switch language with Ctrl+Space",
    "ja": "Ctrl+Space で言語を切り替える",
    "zh-Hant": "使用 Ctrl+Space 切換語言",
    "zh-Hans": "使用 Ctrl+Space 切换语言"
  },
  "Caps Lock으로 언어 전환하기": {
    "en": "Switch language with Caps Lock",
    "ja": "Caps Lock で言語を切り替える",
    "zh-Hant": "使用 Caps Lock 切換語言",
    "zh-Hans": "使用 Caps Lock 切换语言"
  },
  "보조 전환 키를 켜면 기본 전환 키와 함께 동작합니다. 앱이나 시스템의 기존 단축키와 겹칠 수 있으니 필요한 것만 켜세요.": {
    "en": "Extra switch keys work alongside the primary switch key. They may conflict with app or system shortcuts, so enable only what you need.",
    "ja": "追加の切替キーは基本の切替キーと併用できます。アプリやシステムの既存ショートカットと競合する場合があるため、必要なものだけオンにしてください。",
    "zh-Hant": "啟用額外切換鍵時會與主切換鍵同時生效。可能與應用程式或系統既有快速鍵衝突，請僅開啟需要的項目。",
    "zh-Hans": "启用额外切换键时会与主切换键同时生效。可能与应用或系统现有快捷键冲突，请仅开启需要的项目。"
  },
  "추가 한자/기호 키:": {
    "en": "Extra Hanja / symbol key:",
    "ja": "追加の漢字 / 記号キー:",
    "zh-Hant": "額外漢字 / 符號鍵：",
    "zh-Hans": "额外汉字 / 符号键："
  },
  "F9 키로 한자/기호 후보 열기": {
    "en": "Open Hanja/symbol candidates with F9",
    "ja": "F9 キーで漢字/記号候補を開く",
    "zh-Hant": "使用 F9 鍵開啟漢字/符號候選",
    "zh-Hans": "使用 F9 键打开汉字/符号候选"
  },
  "자음 기호 입력:": {
    "en": "Consonant symbol input:",
    "ja": "子音記号入力:",
    "zh-Hant": "子音符號輸入：",
    "zh-Hans": "辅音符号输入："
  },
  "자음만 입력하고 한자 키를 누르면 특수문자·기호 후보 열기": {
    "en": "Open symbol candidates when pressing Hanja after a single consonant",
    "ja": "子音だけ入力して漢字キーを押したときに記号候補を開く",
    "zh-Hant": "輸入單一韓文子音後按漢字鍵開啟特殊符號候選",
    "zh-Hans": "输入单个韩文辅音后按汉字键打开特殊符号候选"
  },
  "ㄱ·ㄴ·ㅁ 같은 자음 한 글자 뒤 한자 키로 문장부호·도형·화살표 등을 입력합니다.": {
    "en": "Type a single consonant such as ㄱ, ㄴ, or ㅁ and press Hanja to insert punctuation, shapes, arrows, and other symbols.",
    "ja": "ㄱ・ㄴ・ㅁ などの子音1文字のあとに漢字キーを押すと、記号・図形・矢印などを入力できます。",
    "zh-Hant": "在 ㄱ、ㄴ、ㅁ 等單一子音後按漢字鍵，即可輸入標點、圖形與箭頭等符號。",
    "zh-Hans": "在 ㄱ、ㄴ、ㅁ 等单个辅音后按汉字键，即可输入标点、图形和箭头等符号。"
  },
  "기본 가나 모드:": {
    "en": "Default kana mode:",
    "ja": "初期かなモード:",
    "zh-Hant": "預設假名模式：",
    "zh-Hans": "默认假名模式："
  },
  "히라가나 (あ, 기본값)": {
    "en": "Hiragana (あ, default)",
    "ja": "ひらがな（あ、初期値）",
    "zh-Hant": "平假名（あ，預設）",
    "zh-Hans": "平假名（あ，默认）"
  },
  "가타카나 (ア)": {
    "en": "Katakana (ア)",
    "ja": "カタカナ（ア）",
    "zh-Hant": "片假名（ア）",
    "zh-Hans": "片假名（ア）"
  },
  "문장부호 스타일:": {
    "en": "Punctuation style:",
    "ja": "句読点スタイル:",
    "zh-Hant": "標點樣式：",
    "zh-Hans": "标点样式："
  },
  "일본어 문장부호 (、。・, 기본값)": {
    "en": "Japanese punctuation (、。・, default)",
    "ja": "日本語句読点（、。・、初期値）",
    "zh-Hant": "日文標點（、。・，預設）",
    "zh-Hans": "日文标点（、。・，默认）"
  },
  "영문 문장부호 (, . /)": {
    "en": "ASCII punctuation (, . /)",
    "ja": "半角句読点（, . /）",
    "zh-Hant": "英文標點（, . /）",
    "zh-Hans": "英文标点（, . /）"
  },
  "영문 문장부호 (, . ? !)": {
    "en": "ASCII punctuation (, . ? !)",
    "ja": "半角句読点（, . ? !）",
    "zh-Hant": "英文標點（, . ? !）",
    "zh-Hans": "英文标点（, . ? !）"
  },
  "문장부호 자동 확정:": {
    "en": "Commit on punctuation:",
    "ja": "句読点で自動確定:",
    "zh-Hant": "輸入標點時自動確認：",
    "zh-Hans": "输入标点时自动确认："
  },
  "문장부호를 입력하면 조합 중인 가나를 바로 확정하기": {
    "en": "Commit composing kana right away when typing punctuation",
    "ja": "句読点を入力すると入力中のかなをすぐ確定する",
    "zh-Hant": "輸入標點時立即確認組字中的假名",
    "zh-Hans": "输入标点时立即确认组字中的假名"
  },
  "빠른 변환 키:": {
    "en": "Quick conversion keys:",
    "ja": "ファンクション変換キー:",
    "zh-Hant": "快速轉換鍵：",
    "zh-Hans": "快速转换键："
  },
  "F6(히라가나)·F7(가타카나)·F8(반각)·F9(전각)·F10(영문) 사용하기": {
    "en": "Use F6 (hiragana), F7 (katakana), F8 (half-width), F9 (full-width), and F10 (Latin)",
    "ja": "F6（ひらがな）・F7（カタカナ）・F8（半角）・F9（全角）・F10（英数）を使う",
    "zh-Hant": "使用 F6（平假名）、F7（片假名）、F8（半形）、F9（全形）、F10（英文）",
    "zh-Hans": "使用 F6（平假名）、F7（片假名）、F8（半角）、F9（全角）、F10（英文）"
  },
  "테마:": {
    "en": "Theme:",
    "ja": "テーマ:",
    "zh-Hant": "佈景主題：",
    "zh-Hans": "主题："
  },
  "시스템 테마 따르기 (기본값)": {
    "en": "Follow system theme (default)",
    "ja": "システムのテーマに従う（初期値）",
    "zh-Hant": "跟隨系統主題（預設）",
    "zh-Hans": "跟随系统主题（默认）"
  },
  "밝게": {
    "en": "Light",
    "ja": "ライト",
    "zh-Hant": "淺色",
    "zh-Hans": "浅色"
  },
  "어둡게": {
    "en": "Dark",
    "ja": "ダーク",
    "zh-Hant": "深色",
    "zh-Hans": "深色"
  },
  "고대비": {
    "en": "High contrast",
    "ja": "ハイコントラスト",
    "zh-Hant": "高對比",
    "zh-Hans": "高对比度"
  },
  "후보 창과 상태 표시 상자에 적용됩니다.": {
    "en": "Applies to the candidate window and the mode indicator box.",
    "ja": "候補ウィンドウと状態表示ボックスに適用されます。",
    "zh-Hant": "套用於候選視窗與狀態顯示方塊。",
    "zh-Hans": "应用于候选窗口和状态显示框。"
  },
  "한 페이지 후보 수:": {
    "en": "Candidates per page:",
    "ja": "1ページの候補数:",
    "zh-Hant": "每頁候選數量：",
    "zh-Hans": "每页候选数量："
  },
  "후보 창 크기:": {
    "en": "Candidate window size:",
    "ja": "候補ウィンドウの大きさ:",
    "zh-Hant": "候選視窗大小：",
    "zh-Hans": "候选窗口大小："
  },
  "상태 표시 크기:": {
    "en": "Indicator size:",
    "ja": "状態表示の大きさ:",
    "zh-Hant": "狀態顯示大小：",
    "zh-Hans": "状态显示大小："
  },
  "작게": {
    "en": "Small",
    "ja": "小",
    "zh-Hant": "小",
    "zh-Hans": "小"
  },
  "보통 (기본값)": {
    "en": "Normal (default)",
    "ja": "標準（初期値）",
    "zh-Hant": "標準（預設）",
    "zh-Hans": "标准（默认）"
  },
  "크게": {
    "en": "Large",
    "ja": "大",
    "zh-Hant": "大",
    "zh-Hans": "大"
  },
  "입력 시작 시 숨기기:": {
    "en": "Hide when typing:",
    "ja": "入力開始時に隠す:",
    "zh-Hant": "開始輸入時隱藏：",
    "zh-Hans": "开始输入时隐藏："
  },
  "글자를 입력하기 시작하면 상태 표시 상자를 바로 숨기기": {
    "en": "Hide the mode indicator box as soon as you start typing",
    "ja": "文字を入力し始めたら状態表示ボックスをすぐ隠す",
    "zh-Hant": "開始輸入文字時立即隱藏狀態顯示方塊",
    "zh-Hans": "开始输入文字时立即隐藏状态显示框"
  },
  "Windows 언어 목록에 추가했습니다. 열려 있는 프로그램은 다시 열어 주세요.": {
    "en": "Added to your Windows languages. Reopen programs that are already open.",
    "ja": "Windows の言語一覧に追加しました。開いているプログラムは開き直してください。",
    "zh-Hant": "已加入 Windows 語言清單。請重新開啟已開啟的程式。",
    "zh-Hans": "已添加到 Windows 语言列表。请重新打开已打开的程序。"
  },
  "Windows 언어 목록에서 easime를 뺐습니다.": {
    "en": "Removed easime from that Windows language.",
    "ja": "Windows の言語一覧から easime を外しました。",
    "zh-Hant": "已從 Windows 語言清單移除 easime。",
    "zh-Hans": "已从 Windows 语言列表中移除 easime。"
  },
  "Windows 언어 목록을 바꾸지 못했습니다. easime를 다시 설치한 뒤 해 보세요.": {
    "en": "Could not change your Windows languages. Reinstall easime and try again.",
    "ja": "Windows の言語一覧を変更できませんでした。easime を再インストールしてからお試しください。",
    "zh-Hant": "無法變更 Windows 語言清單。請重新安裝 easime 後再試。",
    "zh-Hans": "无法更改 Windows 语言列表。请重新安装 easime 后再试。"
  },
  "Excel 같은 오래된 방식의 프로그램:": {
    "en": "Programs that use the older input method, such as Excel:",
    "ja": "Excel など古い方式のプログラム:",
    "zh-Hant": "Excel 等使用舊式輸入法介面的程式：",
    "zh-Hans": "Excel 等使用旧式输入法接口的程序："
  },
  "%1: 문서 안에 바로 입력하기": {
    "en": "%1: type directly in the document",
    "ja": "%1: 文書の中に直接入力する",
    "zh-Hant": "%1：直接在文件中輸入",
    "zh-Hans": "%1：直接在文档中输入"
  },
  "켜면 Windows의 언어 목록에 그 언어와 easime를 추가하고, 이런 프로그램에서만 Windows 키보드를 입력 언어에 맞춰 자동으로 바꿉니다. 끄면 추가한 easime를 빼고, 조합 중인 글자를 커서 옆 창에 보여 줍니다. 추가된 언어는 Windows 설정에서 지울 수 있습니다.": {
    "en": "When on, that language is added to your Windows languages with easime under it, and only in such programs the Windows keyboard follows the language you type. When off, that easime is removed and the text being composed is shown in a window next to the cursor. The added language can be removed in Windows Settings.",
    "ja": "オンにすると、その言語と easime を Windows の言語一覧に追加し、こうしたプログラムでだけ Windows のキーボードを入力言語に合わせて自動で切り替えます。オフにすると追加した easime を外し、入力中の文字をカーソル横のウィンドウに表示します。追加された言語は Windows の設定で削除できます。",
    "zh-Hant": "開啟後，會將該語言與 easime 加入 Windows 語言清單，並只在這類程式中依輸入語言自動切換 Windows 鍵盤。關閉後會移除所加入的 easime，並在游標旁的視窗顯示組字中的文字。加入的語言可在 Windows 設定中刪除。",
    "zh-Hans": "开启后，会将该语言和 easime 添加到 Windows 语言列表，并仅在这类程序中按输入语言自动切换 Windows 键盘。关闭后会移除所添加的 easime，并在光标旁的窗口显示正在组字的内容。添加的语言可在 Windows 设置中删除。"
  },
  "지금은 영어로만 입력됩니다. 한국어·日本語·中文으로도 입력하려면 언어 화면에서 켜 주세요.": {
    "en": "easime currently types English only. To type Korean, Japanese or Chinese too, turn them on in the Languages page.",
    "ja": "現在は英語のみ入力できます。韓国語・日本語・中国語も入力するには、「言語」ページでオンにしてください。",
    "zh-Hant": "目前只能輸入英文。若要同時輸入韓文、日文或中文，請到「語言」頁面開啟。",
    "zh-Hans": "当前只能输入英文。若要同时输入韩文、日文或中文，请到“语言”页面开启。"
  },
  "中文": {
    "en": "Chinese",
    "ja": "中国語",
    "zh-Hant": "中文",
    "zh-Hans": "中文"
  },
  "병음 입력 · 문장 단위 한자 변환 · 간체와 번체(시험 중)": {
    "en": "Pinyin input · converts whole sentences · simplified and traditional (being tested)",
    "ja": "ピンイン入力 · 文単位の漢字変換 · 簡体字と繁体字（試験中）",
    "zh-Hant": "拼音輸入 · 整句轉換 · 簡體與繁體（測試中）",
    "zh-Hans": "拼音输入 · 整句转换 · 简体与繁体（测试中）"
  },
  "중국어 사전:": {
    "en": "Chinese dictionary:",
    "ja": "中国語辞書:",
    "zh-Hant": "中文詞典：",
    "zh-Hans": "中文词典："
  },
  "있음 (파일 %1개). 병음을 한자로 바꿉니다.": {
    "en": "Found (%1 files). Pinyin is converted to characters.",
    "ja": "あり（ファイル %1 個）。ピンインを漢字に変換します。",
    "zh-Hant": "已找到（%1 個檔案）。拼音會轉換為漢字。",
    "zh-Hans": "已找到（%1 个文件）。拼音会转换为汉字。"
  },
  "찾지 못했습니다. 중국어를 켜도 병음이 글자 그대로 입력됩니다. easime 패키지를 다시 설치하거나 사전 파일을 아래 폴더 중 한 곳에 두세요:\n%1": {
    "en": "Not found. Even with Chinese on, pinyin stays letters. Reinstall the easime package, or put the dictionary files in one of these folders:\n%1",
    "ja": "見つかりません。中国語をオンにしてもピンインは文字のまま入力されます。easime パッケージを再インストールするか、辞書ファイルを次のいずれかのフォルダーに置いてください:\n%1",
    "zh-Hant": "找不到。即使開啟中文，拼音也只會以字母輸入。請重新安裝 easime 套件，或將詞典檔放到下列任一資料夾：\n%1",
    "zh-Hans": "找不到。即使开启中文，拼音也只会以字母输入。请重新安装 easime 软件包，或将词典文件放到下列任一文件夹：\n%1"
  },
  "사전 파일 %1개를 모두 읽지 못해 중국어를 켜도 병음이 글자 그대로 입력됩니다. 로그 파일에서 이유를 확인하고 easime 패키지를 다시 설치해 주세요.": {
    "en": "None of the %1 dictionary files could be read, so even with Chinese on, pinyin stays letters. See the log file for the reason and reinstall the easime package.",
    "ja": "辞書ファイル %1 個をすべて読み込めなかったため、中国語をオンにしてもピンインは文字のまま入力されます。ログファイルで理由を確認し、easime パッケージを再インストールしてください。",
    "zh-Hant": "%1 個詞典檔全部無法讀取，即使開啟中文，拼音也只會以字母輸入。請在記錄檔中查看原因，並重新安裝 easime 套件。",
    "zh-Hans": "%1 个词典文件全部无法读取，即使开启中文，拼音也只会以字母输入。请在日志文件中查看原因，并重新安装 easime 软件包。"
  },
  "간체 글꼴이 없어 후보의 일부 글자가 보이지 않을 수 있습니다. 간체 글꼴(예: Noto Sans CJK SC)을 설치해 주세요.": {
    "en": "No font for simplified Chinese is installed, so some characters in the candidates may not be visible. Install one, for example Noto Sans CJK SC.",
    "ja": "簡体字のフォントがないため、候補の一部の文字が表示されないことがあります。簡体字のフォント（例: Noto Sans CJK SC）をインストールしてください。",
    "zh-Hant": "沒有簡體中文字型，候選字中的部分文字可能無法顯示。請安裝簡體中文字型（例如 Noto Sans CJK SC）。",
    "zh-Hans": "没有简体中文字体，候选字中的部分文字可能无法显示。请安装简体中文字体（例如 Noto Sans CJK SC）。"
  },
  "번체 글꼴이 없어 후보의 일부 글자가 보이지 않을 수 있습니다. 번체 글꼴(예: Noto Sans CJK TC)을 설치해 주세요.": {
    "en": "No font for traditional Chinese is installed, so some characters in the candidates may not be visible. Install one, for example Noto Sans CJK TC.",
    "ja": "繁体字のフォントがないため、候補の一部の文字が表示されないことがあります。繁体字のフォント（例: Noto Sans CJK TC）をインストールしてください。",
    "zh-Hant": "沒有繁體中文字型，候選字中的部分文字可能無法顯示。請安裝繁體中文字型（例如 Noto Sans CJK TC）。",
    "zh-Hans": "没有繁体中文字体，候选字中的部分文字可能无法显示。请安装繁体中文字体（例如 Noto Sans CJK TC）。"
  },
  "사전 파일 %1개를 읽지 못해 그 문자(간체 또는 번체)로는 병음이 글자 그대로 입력됩니다. 로그 파일에서 이유를 확인하고 easime 패키지를 다시 설치해 주세요.": {
    "en": "%1 dictionary file(s) could not be read, so in that script (simplified or traditional) pinyin stays letters. See the log file for the reason and reinstall the easime package.",
    "ja": "辞書ファイル %1 個を読み込めなかったため、その字体（簡体字または繁体字）ではピンインが文字のまま入力されます。ログファイルで理由を確認し、easime パッケージを再インストールしてください。",
    "zh-Hant": "有 %1 個詞典檔無法讀取，因此該字體（簡體或繁體）的拼音只會以字母輸入。請在記錄檔中查看原因，並重新安裝 easime 套件。",
    "zh-Hans": "有 %1 个词典文件无法读取，因此该字体（简体或繁体）的拼音只会以字母输入。请在日志文件中查看原因，并重新安装 easime 软件包。"
  },
  "Windows 언어 목록에 추가할까요?": {
    "en": "Add it to your Windows languages?",
    "ja": "Windows の言語一覧に追加しますか？",
    "zh-Hant": "要加入 Windows 語言清單嗎？",
    "zh-Hans": "要添加到 Windows 语言列表吗？"
  },
  "Windows 설정의 언어 목록에 %1와(과) 그 아래의 easime를 추가합니다. 열려 있는 프로그램은 다시 열어야 합니다. 이 스위치를 끄면 추가한 easime를 다시 뺍니다. 추가된 언어 자체는 Windows 설정에서 지울 수 있습니다.": {
    "en": "%1, with easime under it, is added to the languages in Windows Settings. Programs that are open have to be opened again. Turning this switch off removes that easime again; the language itself can be removed in Windows Settings.",
    "ja": "Windows の設定の言語一覧に、%1 とその下の easime を追加します。開いているプログラムは開き直す必要があります。このスイッチをオフにすると、追加した easime を外します。追加された言語自体は Windows の設定で削除できます。",
    "zh-Hant": "會在 Windows 設定的語言清單中加入 %1 及其下的 easime。已開啟的程式需要重新開啟。關閉此開關會移除所加入的 easime，加入的語言本身可在 Windows 設定中移除。",
    "zh-Hans": "会在 Windows 设置的语言列表中添加 %1 及其下的 easime。已打开的程序需要重新打开。关闭此开关会移除所添加的 easime，添加的语言本身可在 Windows 设置中移除。"
  },
  "병음을 치면 후보가 바로 나옵니다. Space는 강조된 후보를, 숫자 키는 그 번호의 후보를 고르고, Enter는 친 글자를 그대로 넣습니다. 성조는 치지 않으며 ü는 v로 칩니다.": {
    "en": "Candidates appear as you type pinyin. Space takes the highlighted candidate, a number key takes the one with that number, and Enter keeps the letters you typed. Type no tones, and v for ü.",
    "ja": "ピンインを打つと候補がすぐに表示されます。Space は強調表示された候補を、数字キーはその番号の候補を選び、Enter は打った文字をそのまま入力します。声調は打たず、ü は v で打ちます。",
    "zh-Hant": "輸入拼音時會立即顯示候選字。Space 選取反白的候選字，數字鍵選取該編號的候選字，Enter 則保留輸入的字母。不需輸入聲調，ü 請輸入 v。",
    "zh-Hans": "输入拼音时会立即显示候选词。Space 选取高亮的候选词，数字键选取该编号的候选词，Enter 则保留输入的字母。无需输入声调，ü 请输入 v。"
  },
  "같은 병음에서 고른 후보만 이 기기에 저장합니다. 외부로 전송하지 않습니다.": {
    "en": "Only the candidate you chose for the same pinyin is stored on this device. Nothing is sent anywhere.",
    "ja": "同じピンインで選んだ候補だけをこの端末に保存します。外部には送信しません。",
    "zh-Hant": "只會在此裝置上儲存您為相同拼音選取的候選字，不會傳送到外部。",
    "zh-Hans": "只会在此设备上保存您为相同拼音选取的候选词，不会发送到外部。"
  },
  "중국어 문장부호 (，。？！, 기본값)": {
    "en": "Chinese punctuation (，。？！, default)",
    "ja": "中国語の句読点（，。？！、既定）",
    "zh-Hant": "中文標點（，。？！，預設）",
    "zh-Hans": "中文标点（，。？！，默认）"
  },
  "중국어 학습 기록을 지울까요?": {
    "en": "Clear the Chinese learning history?",
    "ja": "中国語の学習履歴を消去しますか？",
    "zh-Hant": "要清除中文學習記錄嗎？",
    "zh-Hans": "要清除中文学习记录吗？"
  },
  "이 기기에 저장된 중국어 후보 학습 기록(간체와 번체)을 삭제합니다. 설정 파일과 사전은 바뀌지 않습니다.": {
    "en": "This deletes the Chinese candidate history (simplified and traditional) stored on this device. The settings file and the dictionaries stay as they are.",
    "ja": "この端末に保存された中国語候補の学習履歴（簡体字と繁体字）を削除します。設定ファイルと辞書は変わりません。",
    "zh-Hant": "將刪除此裝置上儲存的中文候選字學習記錄（簡體與繁體）。設定檔與詞典不會變更。",
    "zh-Hans": "将删除此设备上保存的中文候选词学习记录（简体与繁体）。设置文件与词典不会更改。"
  },
  "중국어 학습 기록을 지웠습니다.": {
    "en": "The Chinese learning history was cleared.",
    "ja": "中国語の学習履歴を消去しました。",
    "zh-Hant": "已清除中文學習記錄。",
    "zh-Hans": "已清除中文学习记录。"
  },
  "지울 중국어 학습 기록이 없습니다.": {
    "en": "There is no Chinese learning history to clear.",
    "ja": "消去する中国語の学習履歴はありません。",
    "zh-Hant": "沒有可清除的中文學習記錄。",
    "zh-Hans": "没有可清除的中文学习记录。"
  }
};
// END TABLE

// One of `languages` for a tag such as "ja-JP", "zh_TW" or "zh-Hant-HK";
// "" when the tag is none of them.
function pick(tag) {
    var t = String(tag).replace(/_/g, "-").toLowerCase()
    if (/^ko(-|$)/.test(t)) {
        return "ko"
    }
    if (/^ja(-|$)/.test(t)) {
        return "ja"
    }
    if (/^en(-|$)/.test(t)) {
        return "en"
    }
    if (/^zh(-|$)/.test(t)) {
        // Traditional characters: the Hant script, or Taiwan, Hong Kong, Macau.
        if (t.indexOf("-hant") >= 0 || /-(tw|hk|mo)(-|$)/.test(t)) {
            return "zh-Hant"
        }
        return "zh-Hans"
    }
    return ""
}

// The display language: what was asked for, else the first of the system's
// languages that we have, else English.
function detect(requested, uiLanguages) {
    if (requested !== "" && pick(requested) !== "") {
        return pick(requested)
    }
    for (var i = 0; i < uiLanguages.length; ++i) {
        if (pick(uiLanguages[i]) !== "") {
            return pick(uiLanguages[i])
        }
    }
    return "en"
}

function requestedIn(args) {
    for (var i = 0; i < args.length; ++i) {
        if (String(args[i]).indexOf("--ui-language=") === 0) {
            return String(args[i]).substring("--ui-language=".length)
        }
    }
    return ""
}

var current = detect(requestedIn(Qt.application.arguments), Qt.locale().uiLanguages)
console.info("UI-LANGUAGE " + current)

// Apply the saved [general] ui_language preference unless a CLI
// `--ui-language=` override is active. Returns true when `current` changed.
function applySaved(code) {
    var cli = requestedIn(Qt.application.arguments)
    if (cli !== "" && pick(cli) !== "") {
        return false
    }
    var target = ""
    if (code === "ko") {
        target = "ko"
    } else if (code === "en") {
        target = "en"
    } else if (code === "ja") {
        target = "ja"
    } else if (code === "zh_hant") {
        target = "zh-Hant"
    } else if (code === "zh_hans") {
        target = "zh-Hans"
    } else {
        target = detect("", Qt.locale().uiLanguages)
    }
    if (target === current) {
        return false
    }
    current = target
    console.info("UI-LANGUAGE " + current)
    return true
}

// Source texts that lack a translation, as "language: text".
function incomplete() {
    var gaps = []
    for (var source in table) {
        for (var i = 1; i < languages.length; ++i) {
            if (!table[source][languages[i]]) {
                gaps.push(languages[i] + ": " + source)
            }
        }
    }
    return gaps
}

// The text in the display language. Korean is the source text itself.
function t(source) {
    if (current === "ko") {
        return source
    }
    var entry = table[source]
    if (entry === undefined || !entry[current]) {
        console.info("MISSING-TRANSLATION " + current + " " + source)
        return source
    }
    return entry[current]
}

// Switch the display language (for tests; the program never calls this).
function use(language) {
    current = language
}

// True when the display language is not the one the texts were written in.
function isDraft() {
    return current !== "ko"
}
