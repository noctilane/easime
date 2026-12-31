# 공통 코어와 엔진 구현 현황

기준: 2026-12-31. 모든 OS가 같은 코드로 쓰는 부분이다. 한눈에 보는 현황은 [status.md](../status.md), 코어와 어댑터를 나누는 기준과 OS별 경로는 [platforms.md](../platforms.md), OS별 구현은 [linux-kde.md](linux-kde.md)와 [windows.md](windows.md)다.

코어 크레이트는 OS·UI 의존성이 없고, 모든 OS의 CI(Linux 전체, Windows·macOS는 포터블 크레이트)에서 `clippy -D warnings`와 `test`를 통과한다. 이 시험은 코어가 맞다는 증거이지, 실제 데스크톱에서 입력이 된다는 증거가 아니다. 실제로 써 본 범위는 [KDE](../testing/kde.md)·[Windows](../testing/windows.md) 시험 기록에 있다.

## 크레이트별 상태

모두 구현되어 있다. 크레이트가 전체 구조에서 어디에 놓이는지는 [architecture.md](../architecture.md).

| 크레이트 | 들어 있는 것 |
|---|---|
| `ime-core` | `KeyEvent`, `InputEngine`, `EngineOutput`, `CandidateList`(쪽당 5–9개, 기본 9), `LanguageSwitcher`·`SwitchMode`, 학습 기록(`learning`), `Language`, `Os` |
| `ime-session` | `Session`, `ToggleTracker`(전환 키 판정), 사전 공유(`dictionary`), `ConfigReloader`(`reload`), 언어 글자(`indicator`), 후보창 문구(`candidate`), 클립보드 기록(`clipboard`), 색(`theme`) |
| `engine-hangul` | 두벌식 조합, 한 글자 한자·자음 기호 변환 |
| `engine-japanese` | 로마자 → 가나, 단어 단위 사전 변환, 사전 로더 |
| `engine-chinese` | 병음 → 간체·번체, 문장·단어 후보, 사전 로더 |
| `easime-dict-tool` | Mozc OSS 사전, 병음 단어 목록·OpenCC → easime 이진 사전 |
| `easime-config` | TOML 설정 읽기·쓰기, OS별 경로, 시스템 언어 읽기 |
| `easime-settings-model` | 설정 앱이 보여 주는 값과 저장 규칙, 내보내기·가져오기, 사전 상태(UI 툴킷 없음, 두 설정 앱이 공유) |
| `easime-cli` | 터미널 데모 |

`ime_core::contract`가 모든 엔진이 같은 약속(`wants_key`, `takes_key`)을 지키는지 시험한다.

## 한글 엔진 (`engine-hangul`)

- 두벌식 표준 자판, 겹모음(ㅘ ㅙ ㅚ ㅝ ㅞ ㅟ ㅢ), 겹받침, 종성의 다음 음절 초성 이동(`갑`+`ㅏ` → `가바`, `값`+`ㅏ` → `갑사`).
- 백스페이스는 자모 단위가 기본(`한` → `하` → `ㅎ`)이고 설정에서 글자 단위로 바꿀 수 있다.
- **한자·기호 변환**: 조합 중인 한 글자나 자음에서 한자 키를 누르면 후보가 열린다. ↑↓/Space로 이동, PgUp/PgDn·←→로 쪽 이동, Enter나 보이는 쪽의 번호로 확정, Esc/Backspace로 한글 조합에 돌아간다. 확정하기 전에 언어를 바꾸거나 포커스가 나가면 원래 한글이 확정된다.
- 후보가 없거나 후보창을 띄울 수 없으면 한글을 그대로 둔다. 후보 없음 알림(`CandidateNotice::NoCandidates`)은 첫 실패 때 한 번만 낸다.
- 한자 키로 쓰는 키: 키보드의 한자 키, 오른쪽 Ctrl 단독 탭(`[shortcuts] right_ctrl_hanja`, 기본 켬), F9(`f9_hanja`, 기본 끔). 자음 기호는 `[korean] consonant_symbols`(기본 켬).
- 데이터: `data/hanja/single-syllable.txt`(libhangul `hanja.txt`의 한 글자 항목), `data/hanja/mssymbol.txt`(libhangul 원본 그대로, 자음 18자·기호 988개). 라이선스는 [THIRD_PARTY_LICENSES.md](../../THIRD_PARTY_LICENSES.md).
- 단어, 선택 영역, 이미 확정한 글자의 재변환은 없다.

## 일본어 엔진 (`engine-japanese`)

- 로마자 → 히라가나/가타카나. `'`는 대기 중인 `n` 뒤에서만 읽기 구분으로 받는다(`kan'i` → `かんい`).
- Space로 변환을 시작하고 Space/↑↓로 순환, 번호로 선택, Enter로 확정, Esc/Backspace로 가나로 돌아간다. 변환은 **단어 단위**이며 문절 분할과 문맥 변환은 없다. 변환 중에 언어를 바꾸거나 포커스가 나가면 보이는 후보가 한 번 확정된다.
- 마지막 쪽에서 범위를 벗어난 번호는 확정하지 않고 무시한다(한국어 한자도 같다).
- 설정(`[japanese]`): 기본 가나 `kana_mode`, 문장부호 `punctuation_style`(일본어 `、。？！「」` / 영문 `,.?![]`), 문장부호 입력 시 바로 확정 `commit_punctuation`, 빠른 변환 키 `quick_conversion_keys`(조합·변환 중 F6 히라가나, F7 가타카나, F10 반각 영문).
- **학습 기록**(`ime-core`의 `learning`, 중국어와 같이 쓴다): 기본 켬(`learning`). 같은 읽기에서 직접 고른 마지막 후보를 로컬 TSV `japanese-learning.tsv`에 저장해(1만 개까지) 다음 변환의 첫 후보로 올린다. 변환 도중에는 순서를 바꾸지 않는다. 설정 창에서 지우면 다음 변환에 바로 반영되고, 읽지 못한 파일은 덮어쓰지 않는다.
- **사전**: 이진 사전 `.bin`과 직접 만든 TSV를 함께 쓴다(`Dictionary` trait, `LayeredDictionary`). 사전이 없으면 히라가나·가타카나만 후보로 나오고, 첫 변환 때 한 번 알린다(`CandidateNotice::DictionaryMissing`). 사전 상태는 설정 앱의 일반 화면에 있다.
- **데이터**: Mozc OSS 사전(BSD-3, IPAdic·오키나와 사전 포함), 약 36MB. 저장소에는 원본 라이선스만 있고(`data/mozc/`, [THIRD_PARTY_LICENSES.md](../../THIRD_PARTY_LICENSES.md)) 데이터는 `scripts/build-dictionary.sh`가 고정 커밋에서 받아 SHA-256을 확인하고 만든다. CI가 실제 사전으로 `おおさか → 大阪` 조회를 확인한다.

## 중국어 엔진 (`engine-chinese`)

입력 방식의 판단은 사용자가 맡겼다([decisions.md](../decisions.md)).

| 키 | 하는 일 |
|---|---|
| 영문 글자, `'` | 병음을 조합한다. `'`는 음절을 나눈다(`xi'an`). `ü`는 `v`로 친다 |
| Space | 고른 후보를 확정한다. 문장의 앞부분만 고르면 나머지가 이어서 조합된다 |
| `1`–`9` | 보이는 쪽에서 그 번호의 후보. 후보가 없으면 친 글자와 그 숫자를 넣는다 |
| ↑↓, Tab, PgUp/PgDn, `-` `=` | 후보와 쪽 이동 |
| Enter | 친 글자를 그대로 넣는다 |
| Backspace | 마지막으로 한 일을 되돌린다: 고른 뒤에 친 글자를 지우고, 없으면 고른 단어를 되돌린다 |
| Esc | 조합을 버린다 |
| 문장부호 | 가장 그럴듯한 문장을 확정하고 중국어 부호를 넣는다(`，。？！：；（）“”`). 숫자 뒤의 `.`와 `:`는 그대로다 |
| 대문자 | 그때부터 라틴 글자로 조합한다 |

- **후보**: 첫 후보는 친 글자 전체의 문장(단어 빈도로 고름), 그다음은 앞부분에 맞는 단어들이다. 끝까지 치지 않은 음절(`nih`)도 받고, `sh`·`zh`·`ch`는 한 음절의 앞부분으로도 두 음절로도 읽는다(`sh` → 是, 上海). 치는 동안 후보창이 보인다(`CandidateList::while_typing`): Space가 다음 후보가 아니라 확정이라는 것을 안내 줄이 알린다.
- **글자를 잃지 않는다**: 언어 전환·포커스 이탈·Ctrl 단축키는 고른 단어와 친 글자를 확정한다. 프런트엔드가 후보창을 띄우지 못하면(`InputEngine::withdraw_candidates`) 보이지 않는 후보를 고르지 않고 글자를 둔다. 한 번에 조합하는 글자는 128자까지이고, 더 치면 그때까지의 문장을 확정하고 이어 간다. 클립보드 검색창은 후보창이 없으므로 병음 글자만 받는다(`Session::process_key_without_window`). 단어를 확정한 키를 누르고 있어도 반복이 문서에 들어가지 않는다(`candidate::ends_choice`).
- **간체와 번체**: 엔진은 하나이고 사전과 일부 부호가 다르다. 번체 사전은 같은 단어 목록을 OpenCC로 바꾼 것이다.
- **학습 기록**: 기본 켬(`[chinese] learning`). 글자가 문서에 들어갈 때 기록하므로 되돌린 선택은 남지 않는다. 파일은 문자마다 따로다(`chinese-simplified-learning.tsv`, `chinese-traditional-learning.tsv`). 문장부호는 `[chinese] punctuation_style = "chinese" | "ascii"`.
- **사전**: `chinese-simplified.pinyin`(약 6만 2천 단어), `chinese-traditional.pinyin`(약 6만 3천 단어), 각각 1.2MB. 사전이 없으면 병음 글자만 들어가고 한 번 알린다. 출처와 라이선스는 [THIRD_PARTY_LICENSES.md](../../THIRD_PARTY_LICENSES.md).
- **속도**(2026-12-31, 개발용 Linux 컨테이너, 릴리스 빌드): 사전 열기 약 6ms, 키마다 변환 0.5ms 이하.

## 사전을 여는 때

프로세스마다 한 번만 연다(`ime-session`의 `Dictionaries`). Linux 데몬은 그 언어가 켜져 있으면 시작할 때(또는 설정에서 켤 때) 파일을 읽는다(일본어 사전 로드 약 0.1초). Windows는 응용 프로그램마다 DLL이 들어가므로 그 언어를 처음 조회할 때 메모리 매핑으로 연다. 사전 폴더는 [platforms.md](../platforms.md)의 표에 있다.

## 설정과 언어 기본값 (`easime-config`)

- **입력 언어 기본값**(2026-11-07 사용자 결정): 설정 파일에 `languages.enabled`가 없으면 **영어 + 시스템 언어**다. 한국어·일본어·중국어 시스템이면 그 언어만 켜고, 그 밖의 시스템은 영어만 입력된다. 한 번 고르면(빈 목록 포함) 그 선택이 우선한다. 시작할 때의 언어는 `[languages] initial = "first_enabled" | "english"`.
- **중국어**는 간체(`chinese_simplified`)와 번체(`chinese_traditional`)가 별개의 입력 언어다(2026-11-07 사용자 결정). 로케일 대응: `zh_TW`/`zh_HK`/`zh_MO`/`Hant` → 번체, `zh_CN`/`zh_SG`/`Hans`/`zh` → 간체.
- 시스템 언어를 읽는 방법과 설정 파일의 위치, 변경 감지는 OS별이다([platforms.md](../platforms.md)). 데몬은 시작할 때와 설정을 다시 읽을 때 시스템 언어를 따랐는지 로그에 남긴다.
- **저장**: 임시 파일에 쓴 뒤 교체하고, 바뀐 키만 고쳐 직접 쓴 주석과 모르는 키를 남기며, 읽을 수 없는 파일은 덮어쓰지 않는다. 초기화와 가져오기는 기존 파일을 `config.toml.bak`으로 남긴다.
- **적용**: 켠 언어, 한국어·일본어·중국어 옵션, 쪽당 후보 수가 바뀌면 조합 중인 글자를 확정하고 엔진을 다시 만든다(지금 언어와 마지막 언어는 지킨다). 단축키나 모양만 바뀌면 조합을 건드리지 않는다.

## 언어 전환 (2026-11-09 사용자 결정)

- `SwitchMode::ToggleLast`(기본)에서 전환 키 한 번은 영어와 마지막으로 쓴 언어 사이를 오가고, `SwitchMode::Cycle`에서는 순환(영어, 켠 언어들)의 다음 언어로 간다. Shift를 누른 채 전환 키를 누르면 어느 모드에서나 순환의 다음 언어다. 설정은 `[languages] switch = "toggle_last" | "cycle"`.
- **마지막 언어는 저장하지 않는다**: 새로 시작하면 켠 언어 중 첫 번째가 마지막 언어다. 영어는 마지막 언어가 아니다. Windows는 앱끼리 지금 언어와 마지막 언어를 공유하므로(`[languages] share_mode`, 기본 켬) 새로 연 앱도 그것을 따른다([windows.md](windows.md)).
- 켠 언어가 영어와 하나뿐이면 두 모드가 같다.
- 전환 키는 한/영 키와 오른쪽 Alt 탭이다(기본은 둘 다). `Shift+Space`, `Ctrl+Space`, `Caps Lock`을 더할 수 있다(기본 끔).
- 오른쪽 Alt 탭은 Shift와 함께 눌러도 전환으로 센다. Ctrl이나 Win, 다른 Alt가 함께면 전환 키가 아니다(`toggle.rs`).

## 아직 없는 것

- 중국어 주음 입력, 대만식 어휘, 문맥을 보는 변환.
- 일본어 문절·문맥 변환.
- 한글 세벌식(엔진은 나중에 붙일 수 있게 설계).
- 상태 표시 글자의 구분(`あ`·`中` 하나에 가나 종류·간체/번체를 겹쳐 넣는 규칙은 정하지 않았다, [DESIGN.md](../../DESIGN.md) 3.5).
