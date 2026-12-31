# 공통 코어와 엔진 구현 현황

기준: 2026-12-31. 모든 OS가 같은 코드로 쓰는 부분이다. 한눈에 보는 현황은 [status.md](../status.md), 코어와 어댑터를 나누는 기준은 [platforms.md](../platforms.md), OS별 구현은 [linux-kde.md](linux-kde.md)와 [windows.md](windows.md)다.

코어 크레이트는 OS·UI 의존성이 없고, 모든 OS의 CI(Linux 전체, Windows·macOS는 포터블 크레이트)에서 `fmt`·`clippy -D warnings`·`test`를 통과한다. 이 시험은 코어가 맞다는 증거이지, 실제 데스크톱에서 입력이 된다는 증거가 아니다.

## 크레이트별 상태

| 크레이트 | 하는 일 | 상태 |
|---|---|---|
| `ime-core` | 키 이벤트(`LanguageSwitcher`의 `toggle`/`advance`, `SwitchMode`), `InputEngine`(`wants_key`, `takes_key`), `EngineOutput`, `CandidateList`(쪽당 5–9개, `while_typing`), 학습 기록(`learning`), `Language`, `Os` | 완료. `ime_core::contract`가 모든 엔진이 같은 약속을 지키는지 시험 |
| `ime-session` | `Session`(시작 언어·언어 전환·엔진 옵션 재적용·후보 조작·`notice`), `ToggleTracker`, 일본어·중국어 사전, `indicator`, `candidate`, `clipboard`(보관 개수·비밀번호 제외 설정), `theme`(`Palette::resolve`) | 완료 |
| `engine-hangul` | 두벌식, 겹모음·겹받침, 자모/글자 단위 백스페이스, 조합 중 한 글자 한자·자음 기호 변환(토글 가능, 후보 없음 1회 알림) | 완료. 한자 변환은 실제 KDE 재검증 필요, 자음 기호·알림은 실제 PC/KDE 확인 전 |
| `engine-japanese` | 로마자 → 히라가나/가타카나(기본 가나·문장부호·자동 확정·빠른 변환 키 설정), Space로 단어 단위 사전 변환(사전 없음 1회 알림), 사전 로더 | 완료. 실제 데스크톱에서는 시험하지 않음 |
| `easime-dict-tool` | Mozc OSS 사전(일본어)과 병음 단어 목록·OpenCC(중국어) → easime 이진 사전 변환기 | 완료 |
| `easime-config` | TOML 설정(기본값 생략 저장, 일반·언어·단축키·한·일·모양·클립보드 세부 옵션), OS별 경로, 원자적 저장, 시스템 언어 읽기 | 완료 |
| `easime-settings-model` | 설정 앱이 보여 주는 값과 변경 저장 규칙, TOML 내보내기/가져오기(검증·`.bak` 백업), 일본어·중국어 사전 상태. UI 툴킷 없음 | 완료(KDE와 Windows 설정 앱이 공유) |
| `easime-cli` | 터미널 데모 | 완료 |
| `engine-chinese` | 병음 → 간체/번체: 음절 나누기, 문장·단어 후보, 문장부호, 사전 로더 | 완료. 실제 데스크톱에서는 시험하지 않음 |

## 한글 엔진 (`engine-hangul`)

- 두벌식 표준 자판, 겹모음(ㅘ ㅙ ㅚ ㅝ ㅞ ㅟ ㅢ), 겹받침, 종성의 다음 음절 초성 이동(`갑`+`ㅏ` → `가바`, `값`+`ㅏ` → `갑사`).
- 백스페이스는 자모 단위가 기본(`한` → `하` → `ㅎ`)이고 설정에서 글자 단위로 바꿀 수 있다.
- **한자·기호 변환(조합 중 한 글자·자음)**: 한자 키 → ↑↓/Space 이동, PgUp/PgDn·←→ 쪽 이동, Enter 또는 현재 쪽의 `1..=page_size`로 확정, Esc/Backspace는 한글 조합으로 복귀. 자음 기호 변환은 `[korean] consonant_symbols`로 켜고 끌 수 있다(기본 켬). 후보가 없거나 후보창을 띄울 수 없으면 글자를 잃지 않으며, 후보 없음 알림(`CandidateNotice::NoCandidates`)은 첫 실패 시 한 번만 낸다. 한자 데이터는 `data/hanja/single-syllable.txt`(libhangul `hanja.txt`의 한 글자 항목), 자음 기호 데이터는 `data/hanja/mssymbol.txt`(libhangul 원본 그대로: `ㄱ`–`ㅎ`·`ㄲ`·`ㄸ`·`ㅃ`·`ㅆ` 18자, 988개 기호, 원본 라이선스 보존). 단어·선택 영역·확정한 글자의 재변환은 후속이다.

## 일본어 엔진 (`engine-japanese`)

- 로마자 → 히라가나/가타카나(`'`는 대기 중인 `n` 뒤에서만 읽기 구분으로 받아 `kan'i → かんい`를 만든다). 기본 가나 모드(`[japanese] kana_mode`), 문장부호 스타일(`[japanese] punctuation_style`: 일본어 `、。・` / 영문 `, . /`), 문장부호 입력 시 즉시 확정(`[japanese] commit_punctuation`), 조합·변환 중 빠른 변환 키 `F6`(히라가나)·`F7`(가타카나)·`F8`(반각)·`F9`(전각)·`F10`(영문)(`[japanese] quick_conversion_keys`)을 설정할 수 있다. Space로 변환을 시작하고, 후보는 Space/↑↓로 순환, Enter로 확정, Esc/Backspace로 가나로 복귀, 숫자로 선택한다. 변환은 **단어 단위**이며 문절 분할과 문맥 변환은 없다.
- **학습 기록**(`ime-core`의 `learning`, 중국어와 같이 쓴다): 기본 켬(`[japanese] learning = true`). 같은 읽기에서 명시적으로 고른 마지막 후보를 로컬 TSV(오래된 것이 먼저, 1만 개까지; `japanese-learning.tsv`, Linux `$XDG_DATA_HOME/easime/`, Windows `%APPDATA%\easime\`, macOS `~/Library/Application Support/easime/`)에 저장해 다음 변환 시작 시 첫 후보로 올린다(변환 도중 순서는 바꾸지 않는다). 설정 창에서 기록 파일을 삭제하면 다음 변환에 즉시 반영된다. 읽지 못한 파일은 덮어쓰지 않는다.
- **사전**: `Dictionary` trait(`is_available` 포함), `MemoryDictionary`(TSV), `FileDictionary`(이진, 로드 약 0.1초, Windows는 읽기 전용 메모리 매핑), `LayeredDictionary`, `load_default()`. 사전 폴더는 OS별이다(`loader.rs`, `ime-core::Os`): Linux는 `~/.local/share/easime/dictionary`와 `/usr/share/easime/dictionary`, Windows는 `%APPDATA%\easime\dictionary`와 DLL 옆 `dictionary`. 사전이 없으면 가나(히라가나·가타카나)만 후보로 나오고, 첫 변환 시 `CandidateNotice::DictionaryMissing`을 한 번만 낸다.
- **데이터**: Mozc OSS 사전(BSD-3, IPAdic·오키나와 사전 포함)을 `scripts/fetch-mozc-dictionary.sh`(고정 커밋, SHA-256 검증)로 받아 `scripts/build-dictionary.sh sample|mozc`로 이진 사전을 만든다. 저장소에는 데이터가 없고 원본 라이선스만 `data/mozc/`와 [THIRD_PARTY_LICENSES.md](../../THIRD_PARTY_LICENSES.md)에 있다. 패키지와 CI는 실제 Mozc 사전을 쓰고 `おおさか → 大阪` 조회를 확인한다.
- 후보창의 쪽 크기(`appearance.candidate_page_size`, 5–9, 기본 9)와 쪽 기준 숫자 선택을 한국어·일본어가 같이 따른다. 마지막 쪽에서 범위를 벗어난 숫자는 확정하지 않고 무시한다.
- 사전 상태(있음·찾지 못함·읽지 못함)는 설정 앱의 일반 화면에 있다. 입력 중에는 첫 변환 시도 때 후보창 안내 줄에 한 번만 알린다.

## 중국어 엔진 (`engine-chinese`)

2026-12-31 추가. 입력 방식의 판단은 사용자가 맡겼다([decisions.md](../decisions.md)).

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
- **학습 기록**: 기본 켬(`[chinese] learning`). 고른 후보를 다음에 앞으로 올린다. 글자가 문서에 들어갈 때 기록하므로 되돌린 선택은 남지 않는다. 파일은 문자마다 따로다(`chinese-simplified-learning.tsv`, `chinese-traditional-learning.tsv`, 일본어 기록과 같은 폴더). 설정 창의 중국어 화면에서 끄고 지운다. 문장부호는 `[chinese] punctuation_style = "chinese" | "ascii"`.
- **사전**: `chinese-simplified.pinyin`(약 6만 2천 단어), `chinese-traditional.pinyin`(약 6만 3천 단어), 각각 1.2MB. 일본어 사전과 같은 폴더에 설치하고 첫 입력 때 연다. `scripts/fetch-chinese-dictionary.sh`(고정 커밋, SHA-256 검증)로 받아 `scripts/build-dictionary.sh chinese`로 만든다. 출처와 라이선스는 [THIRD_PARTY_LICENSES.md](../../THIRD_PARTY_LICENSES.md). 사전이 없으면 병음 글자만 들어가고 한 번 알린다.
- **속도**(2026-12-31, 개발용 Linux 컨테이너, 릴리스 빌드): 사전 열기 약 6ms, 키마다 변환 0.5ms 이하.

## 설정과 언어 기본값 (`easime-config`)

- **입력 언어 기본값**(2026-11-07 사용자 결정): 설정 파일에 `languages.enabled`가 없으면 **영어 + 시스템 언어**다. 한국어·일본어·중국어(간체/번체) 시스템이면 그 언어만 켜고, 그 밖의 시스템(영어, 프랑스어 등)은 모두 꺼 영어만 입력된다. 한 번 고르면(`enabled = [...]`, 빈 목록 포함) 그 선택이 우선한다. 시작 언어(`[languages] initial = "first_enabled" | "english"`)로 시작 시 기본 모드를 고를 수 있다.
- 시스템 언어는 Linux에서 `LANGUAGE`(C/POSIX 로케일이면 무시), `LC_ALL`, `LC_MESSAGES`, `LANG` 순으로, Windows에서 `GetUserPreferredUILanguages`로 읽는다(`locale.rs`, macOS는 아직 없음). 데몬은 시작할 때와 설정을 다시 읽을 때 어느 쪽인지 로그에 남긴다.
- **중국어**는 간체(`chinese_simplified`)와 번체(`chinese_traditional`)가 별개의 입력 언어다(2026-11-07 사용자 결정). 로케일 대응: `zh_TW`/`zh_HK`/`zh_MO`/`Hant` → 번체, `zh_CN`/`zh_SG`/`Hans`/`zh` → 간체. 중국어 시스템이면 그 문자의 중국어가 기본으로 켜진다.
- 설정 파일 위치: Linux `~/.config/easime/config.toml`, Windows `%APPDATA%\easime\config.toml`, macOS `~/Library/Application Support/easime/config.toml`. 저장은 임시 파일 후 교체(원자적)이고, 읽을 수 없는 파일은 덮어쓰지 않으며, TOML 내보내기/가져오기(유효성 검증 및 기존 파일 `.bak` 보관)를 지원한다.
- 설정 변경 감지는 OS별이다: Linux는 inotify(즉시), Windows는 `ConfigReloader`가 키·포커스 같은 일이 있을 때 파일 시각을 본다([platforms.md](../platforms.md)).

## 언어 전환 (2026-11-09 사용자 결정)

- `ime_core::LanguageSwitcher`가 순환(영어, 켠 언어들)과 "마지막 언어"를 들고 있다. `SwitchMode::ToggleLast`(기본)에서 전환 키 한 번은 영어와 마지막으로 쓴 언어 사이를 오가고, `SwitchMode::Cycle`에서는 순환의 다음 언어로 간다. `advance`(Shift를 누른 채 전환 키)는 어느 모드에서나 순환의 다음 언어다. 언어를 고르거나(`select`) 순환으로 가면 그 언어가 마지막 언어가 된다. 영어는 마지막 언어가 아니다.
- 설정은 `[languages] switch = "toggle_last" | "cycle"`(`easime-config`, 기본은 파일에 쓰지 않는다). 설정이 바뀌면 현재 언어와 마지막 언어를 지킨다.
- **마지막 언어는 기억하지 않는다**: 새로 만든 전환기는 켠 언어 중 첫 번째에서 시작하고 그것이 마지막 언어다(Windows는 프로그램마다 따로이므로 프로그램을 새로 열면 첫 언어로 돌아간다).
- 켠 언어가 영어와 하나뿐이면 두 모드가 같다.
- 전환 키 판정(`toggle.rs`)은 Shift 여부를 프런트엔드에서 받는다. 오른쪽 Alt 탭은 Shift와 함께 눌러도 전환으로 센다(그때는 `Next`). Ctrl이나 Win, 다른 Alt가 함께면 전환 키가 아니다.

## 아직 없는 것

- 중국어 주음 입력, 대만식 어휘, 문맥을 보는 변환.
- 일본어 문절·문맥 변환.
- 한글 세벌식(엔진은 나중에 붙일 수 있게 설계).
- 상태 표시 글자의 구분(`あ`·`中` 하나에 가나 종류·간체/번체를 겹쳐 넣는 규칙은 정하지 않았다, [DESIGN.md](../../DESIGN.md) 3.5).
