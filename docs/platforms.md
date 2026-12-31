# easime 플랫폼별 코어 공유 범위와 OS 의존 항목

easime는 Linux(KDE → GNOME) → Windows → macOS 순서로 간다([decisions.md](decisions.md)).
입력기는 OS마다 키를 받는 방식, 글자를 넣는 방식, 창을 띄우는 방식이 다르다.
이 문서는 **무엇을 모든 OS가 같은 코드로 공유하고, 무엇을 OS마다 따로 만드는지**를 정한다.
새 프런트엔드를 만들거나 로직을 어디에 넣을지 고민할 때 먼저 읽는다. 구조의 큰 그림은 [architecture.md](architecture.md), 각 OS의 구현은 [implementation/](implementation/core.md)에 있다.

## 읽는 법: 상태 표기

없는 것을 있는 것처럼 쓰지 않는다.

| 표기 | 뜻 |
|---|---|
| **있음** | 코드가 있고 테스트나 CI가 확인한다. 사람이 써 본 것은 시험 번호(K·J·W)를 적는다 |
| **있음(미검증)** | 코드는 있으나 그 OS에서 실제로 돌려 본 적이 없다 |
| **계획** | 설계 메모만 있다. 코드 없음 |
| **조사 필요** | 그 OS의 동작을 아직 확인하지 않았다. "예상"은 결정이나 사실이 아니다 |

## 세 계층

```
┌───────────────────────────────────────────────────────────────┐
│ 공통 코어   모든 OS가 같은 코드. 모든 OS의 CI에서 빌드·테스트     │
│   ime-core  ime-session  engine-hangul  engine-japanese       │
│   engine-chinese  easime-config  easime-settings-model        │
│   (easime-dict-tool, easime-cli)                              │
├───────────────────────────────────────────────────────────────┤
│ OS 어댑터   프런트엔드. OS의 입력기 API ↔ 코어                  │
│   frontend-wayland (있음)  frontend-tsf (있음)                 │
│   frontend-ibus (계획)  macOS 껍데기(Swift) + easime-ffi (계획) │
├───────────────────────────────────────────────────────────────┤
│ OS 고유     코어 밖. 설정 앱, 설치·등록, 트레이, 프로세스 구조    │
│   settings/kde (있음)  settings/windows (있음)  macOS (계획)   │
│   deb/rpm (있음)  MSI·setup.exe (있음)  pkg (계획)             │
└───────────────────────────────────────────────────────────────┘
```

### 어디에 넣을지 정하는 기준

- **"키를 받았을 때 무엇이 일어나야 하는가"는 코어**에 둔다. 같은 타이핑은 어느 OS에서나 같은 결과를 내야 한다.
  예: 한/영 키는 누르는 즉시 전환, 오른쪽 Alt는 단독으로 눌렀다 뗄 때만 전환, 전환 직전에 조합 중인 글자를 확정, 후보창을 못 띄우면 변환을 취소.
- **"그것을 OS에서 어떻게 받고 어떻게 보여 주는가"는 어댑터**에 둔다. 키 코드 표, 글자를 넣는 API, 창, 타이머, 파일 감시.
- 확인 질문 두 가지: ① OS의 키 코드·프로토콜·창 타입이 코드에 나오는가? → 어댑터. ② 둘 이상의 OS에서 같은 결과여야 하는가? → 코어.
  둘 다 해당하면 코어에 규칙을 두고, OS가 달라지는 부분만 인자(예: `KeyRole`)나 함수 이음새로 뺀다.
- 코어 크레이트는 OS·UI 의존성(Wayland, X11, Qt, Win32)을 갖지 않는다([AGENTS.md](../AGENTS.md)). OS별 경로 같은 불가피한 차이는 **OS를 인자로 받는 순수 함수**로 두어서 어느 OS에서든 모든 OS의 규칙을 테스트할 수 있게 한다.

## 공통 코어가 가진 것

크레이트마다 무엇이 들어 있는지는 [implementation/core.md](implementation/core.md)에 있다. 여기서는 OS에 따라 달라지는 이음새만 적는다. 표에 없는 크레이트(`engine-hangul`, `easime-settings-model` 등)에는 이음새가 없다.

| 크레이트 | OS 이음새 |
|---|---|
| `ime-core` | `Os` enum의 정의 |
| `ime-session` | 키 식별은 어댑터가 `KeyRole`로, 로그는 `LogFn`으로 준다. `kdeglobals` 경로와 테마 읽기(`theme.rs`) |
| `engine-japanese` | 사전 폴더(`loader.rs`). `engine-chinese`도 같은 폴더를 쓴다 |
| `easime-config` | 설정·학습 기록·로그 위치(`store.rs`), 시스템 언어 읽기(`locale.rs`) |

코어를 쓰는 방법은 한 줄이다. 어댑터가 OS의 키를 `KeyEvent`로 바꿔 `Session::process_key`에 주고, 돌아온 `EngineOutput`(확정할 글자, 조합 중인 글자, 후보 목록, 알림)을 OS의 방식으로 보여 준다.

## 어댑터가 제공해야 하는 것 (계약)

새 OS의 프런트엔드는 아래를 모두 구현해야 한다. 오른쪽 열은 Linux/Wayland(`frontend-wayland`)에서 어디에 있는지다.

| # | 어댑터의 일 | 코어와의 접점 | Wayland에서 |
|---|---|---|---|
| 1 | OS 키를 `KeyEvent`(+`Modifiers`)로 바꾼다 | `ime_core::Key` | `translate.rs` (X keysym) |
| 2 | 각 키가 전환 키인지 분류한다 | `KeyRole` → `ToggleTracker` | `translate.rs`의 `toggle_role` |
| 3 | 엔진이 소비하지 않은 키는 앱에 돌려주고, 소비한 키는 뗌 이벤트까지 처리한다 | `EngineOutput::handled`, `Session::wants_key`·`takes_key` | `app.rs`의 `on_key`, `Swallowed` |
| 4 | 확정할 글자와 조합 중인 글자를 앱에 넣는다 | `EngineOutput::commit`, `preedit` | `app.rs`의 `apply` |
| 5 | 포커스가 들어오면 `Session::reset`, 나가면 `Session::flush` 결과를 확정한다 | `Session` | `activate`, `release_focus` |
| 6 | 후보 목록을 화면에 띄운다. **띄울 수 없으면 `Session::without_candidates`** | `CandidateList`, `Session` | `candidate.rs`, `panel.rs` |
| 7 | 언어 전환 때 상태(언어 글자)를 보여 준다 | `language_glyph` | `indicator.rs`, `panel.rs` |
| 8 | 설정 파일이 바뀌면 `Session::apply_config`(+전환 키 설정 갱신) | `Config`, `Session` | `watch.rs`, `on_settings_event` |
| 9 | 로그를 남긴다 | `LogFn` | `log.rs` |
| 10 | OS가 키 반복을 해 주지 않으면 직접 반복한다 | 없음(어댑터 몫) | `repeat.rs`, `timer.rs` |
| 11 | 사전 폴더에 사전을 두고, 시스템 언어를 코어에 알려 준다 | `default_dictionary_dirs`, `languages_for_tags` | 패키지가 `/usr/share/easime/dictionary`에 둔다 |

## OS별로 어디까지가 코어인가

모든 OS에서 코어는 같다. OS마다 달라지는 것은 어댑터 쪽과 그 주변이다.
**"예상"은 조사 전의 짐작**이므로 그 OS 프런트엔드를 만들 때 확인한다.

### Linux — KDE Plasma 6 (Wayland): 있음

- 데몬 하나(`easime`)를 KWin이 가상 키보드로 실행하고 모든 창이 이 프로세스를 공유한다. 그래서 "전체 공통 입력 상태"가 자연스럽게 지켜지고 사전도 한 번만 열린다.
- 어댑터는 `frontend-wayland`: `zwp_input_method_v1`, 키보드 grab과 xkb 키맵, 우리 쪽 키 반복, 입력 패널 창(상태 박스와 후보창), inotify 설정 감시.
- 구현과 확인한 범위: [implementation/linux-kde.md](implementation/linux-kde.md).

### Linux — GNOME (IBus 호환): 계획

- 코어는 그대로다. 어댑터는 `frontend-ibus`(IBus 호환 D-Bus 서비스, 조사 필요)다.
- 예상: 키는 IBus가 전달하므로 키 반복은 우리 몫이 아니다(조사 필요). 상태 표시는 GNOME 입력 소스 표시기에 기댄다. 트레이가 없다.
- Wayland 어댑터와 달라지는 것: 프로토콜, 키 코드 해석, 창 표시. 전환 키 판정·세션·엔진은 같다.

### Windows (TSF): 있음

구현, 등록, 설치, 확인한 범위는 **[implementation/windows.md](implementation/windows.md)**에 있다. 여기서는 코어와 어댑터를 나누는 관점에서 Windows만의 차이를 적는다.

- 코어는 `frontend-tsf`(`cdylib` DLL)에 정적으로 링크된다. 키가 하는 일(`typing`), 키 코드 해석(`keys`), 프로필·순환(`profiles`), 후보 내용(`page`), 상자 위치 규칙(`placement`) 등은 Windows API 없이 되어 모든 OS의 CI가 시험하고, `service.rs`가 그 결과를 편집 세션 안에서 문서에 쓴다.
- **프로세스**: DLL은 **응용 프로그램마다** 로드되어 프로세스마다 `Session`이 하나씩 생긴다. 현재 언어와 마지막 언어는 세션 내 공유 메모리(`shared_mode`)로 나눠 갖고, 조합 중이 아닐 때 따라간다. 접근이 거부되는 앱(AppContainer 등)은 따로 동작한다. 실제 PC 확인 전이다.
- **사전**: 앱마다 읽으면 비싸므로 읽기 전용 메모리 매핑으로 처음 조회할 때 연다. 프로세스들이 같은 페이지를 나눠 쓰는지는 재지 않았다.
- **32비트 앱**은 32비트 DLL이 필요하므로 같은 crate를 i686으로도 빌드해 함께 설치한다(2026-11-11).
- **키를 가져갈지 먼저 묻는다**(`OnTestKeyDown`). 가져가겠다고 하고 `OnKeyDown`에서 통과시키면 옛 입력기 인터페이스를 쓰는 프로그램(Excel)에서 그 키가 사라진다(2026-12-04 보고). 그래서 조합을 끝내고 넘길 키는 물을 때 조합을 확정하고 "안 가져간다"고 답한다.
- **먹은 키를 다시 보낼 수 없다**. 그래서 오른쪽 Alt 누름은 앱에 그대로 가고 탭의 뗌에서만 전환한다.
- **AltGr**: 일부 자판에서 오른쪽 Alt는 Ctrl+Alt로 온다. 수정 키가 함께 눌린 오른쪽 Alt는 `Typist`가 `KeyRole::Other`로 분류해 전환을 막는다(실제 AltGr 자판 PC 시험은 아직).
- **앱이 정한 것을 따른다**: 비밀번호 칸(`GUID_COMPARTMENT_KEYBOARD_DISABLED`)이나 글을 받지 않는 곳(`GUID_COMPARTMENT_EMPTYCONTEXT`)에서는 전환 키를 포함해 모든 키를 앱에 넘기고, `VK_PACKET`은 키 위치로 읽지 않는다.
- **Windows 키보드 언어**: 옛 인터페이스 프로그램에서는 easime가 어느 Windows 언어 아래에서 선택되었는지에 따라 동작이 달라진다. 그래서 그런 프로그램에서만 입력 언어에 맞는 언어 아래의 easime로 옮긴다([windows.md](implementation/windows.md)의 "Excel과 Windows 키보드 언어").
- **등록**: 프로필은 하나이고 설치 프로그램은 한국어 아래에만 켠다. 그 안에서 전환 키가 Linux와 같은 규칙으로 언어를 바꾼다. 사용자가 가진 언어와 日本語·中文 아래에는 목록에 보이게만 한다([decisions.md](decisions.md) "Windows 등록 방식").

### macOS (InputMethodKit): 계획

- 프로세스: 입력기는 별도 프로세스(`.app` 번들)이므로 Linux 데몬처럼 프로세스 하나가 모든 창을 맡는다(예상). 코어는 Rust 정적 라이브러리로 만들고 Swift 껍데기가 `easime-ffi`(계획) 경계 뒤의 `Session`을 부른다.
- 어댑터가 하는 일: `IMKInputController`로 키 수신(키 코드는 macOS 키 코드), 조합 중 글자와 확정, 후보창(IMK의 후보 창 사용 가능, 조사 필요).
- **macOS에서 달라질 가능성이 큰 것** (모두 조사 필요):
  - 일반 Mac 키보드에는 전용 한/영 키가 없다. 전환 키의 기본값과 선택지는 **제품 결정이 필요하다**(OS의 입력 소스 전환 단축키와의 관계 포함).
  - 오른쪽 Option을 단독으로 눌렀다 떼는 것은 키 이벤트가 아니라 수정 키 상태 변화로 온다. `ToggleTracker`에 줄 "누름/뗌"으로 어댑터가 바꿔 주어야 한다.
  - 언어 상태는 메뉴 막대의 입력 소스 메뉴가 보여 준다. 커서 옆 상태 박스를 쓸지는 따로 정한다.
  - 일본어에서 macOS 기본 입력기와 겹치는 키 동작(예: 변환 키)은 시험해 보아야 한다.
- 코어 바깥: SwiftUI 설정 앱, `.pkg`(서명·공증).

## OS 의존 항목 목록

코어 안에 있어도 OS에 따라 달라지는 것과 어댑터에 있는 것을 모았다. 코드를 고치면 이 표도 고친다. 긴 설명은 표 아래에 있다.

"W… 보고"는 [Windows 시험](testing/windows.md)에서 문제 없다는 보고를 받았다는 뜻이다(상세 미기록).

| 항목 | 위치 | Linux | Windows | macOS |
|---|---|---|---|---|
| 설정 파일 위치 | `easime-config/src/store.rs` | **있음** `~/.config/easime/config.toml` (`XDG_CONFIG_HOME`) | **있음** `%APPDATA%\easime\config.toml` (W16 보고) | **있음(미검증)** `~/Library/Application Support/easime/config.toml` |
| 학습 기록 위치 | `easime-config/src/store.rs` | **있음** `~/.local/share/easime/` (`XDG_DATA_HOME`) | **있음(미검증)** `%APPDATA%\easime\` | **있음(미검증)** `~/Library/Application Support/easime/` |
| 설정 저장(임시 파일 후 교체) | `easime-config/src/store.rs` | **있음** | **있음**. 다른 프로세스가 파일을 열고 있을 때는 조사 필요 | **있음(미검증)** |
| 설정 변경 감지 | `frontend-wayland/src/watch.rs`, `ime-session/src/reload.rs` | **있음** inotify(즉시) | **있음** `ConfigReloader`(키·포커스 때 파일 시각을 본다) | **있음(미검증)** 같은 `ConfigReloader`(FSEvents로 바꿀지는 조사 필요) |
| 사전 폴더 | `engine-japanese/src/loader.rs`, `frontend-tsf/src/install.rs` | **있음** `~/.local/share/easime/dictionary`, `/usr/share/easime/dictionary` | **있음** `%APPDATA%\easime\dictionary`, DLL 옆 `dictionary` | **있음(미검증)** `~/Library/…`와 `/Library/Application Support/easime/dictionary` |
| 사전 읽기 | `engine-japanese/src/file_dict.rs`, `ime-session/src/dictionary.rs` | **있음** 언어를 켤 때 파일 전체를 메모리로 | **있음** 처음 조회할 때 읽기 전용 메모리 매핑 | **계획** Linux와 같을 것(예상) |
| 시스템 언어 읽기 | `easime-config/src/locale.rs` | **있음** `LANGUAGE`, `LC_ALL`, `LC_MESSAGES`, `LANG` | **있음** `GetUserPreferredUILanguages` | **없음** 영어만 켜진다(안전한 폴백) |
| 로그 위치와 쓰기 | `easime-config/src/store.rs`, `frontend-wayland/src/log.rs`, `frontend-tsf/src/diag.rs` | **있음** `~/.local/state/easime/easime.log` | **있음** `%LOCALAPPDATA%\easime\easime.log` | 위치만 **있음** `~/Library/Logs/easime/easime.log`, 쓰기는 **계획** |
| 키 코드 → `KeyEvent` | `frontend-wayland/src/translate.rs`, `frontend-tsf/src/keys.rs` | **있음** X keysym(활성 레이아웃을 따름) | **있음** 가상 키 + 스캔 코드(물리 키 기준, 레이아웃과 무관) | **계획** macOS 키 코드 |
| 전환 키 분류(`KeyRole`) | 위 두 파일의 `toggle_role` | **있음** | **있음**. 실제 AltGr 자판은 조사 필요 | **계획** (수정 키 이벤트 조사 필요) |
| 키 반복 | `frontend-wayland/src/repeat.rs`, `timer.rs` | **있음** 직접 반복 | OS가 한다(예상) | OS가 한다(예상) |
| 조합·확정 전달 | `frontend-wayland/src/app.rs`, `frontend-tsf/src/service.rs` | **있음** `commit_string`, `preedit_string` | **있음** TSF composition과 표시 속성(밑줄) | **계획** `setMarkedText`, `insertText` |
| 입력 언어에 맞는 OS 키보드로 옮기기 | `frontend-tsf/src/keyboard.rs`, `switcher.rs` | 필요 없음 | **있음** 옛 인터페이스 프로그램에서만(W26 대기) | 필요 없음(예상) |
| 앱 사이의 입력 모드 공유 | `frontend-tsf/src/shared_mode.rs` | 필요 없음(프로세스 하나) | **있음** 공유 메모리(실제 PC 확인 전) | 필요 없음(예상) |
| 후보창 | `frontend-wayland/src/candidate.rs`, `frontend-tsf/src/candidate.rs`·`element.rs` | **있음** 입력 패널에 직접 그림 | **있음** GDI 창, 직접 그리는 앱에는 TSF UI 요소(W13 보고, W15 미시험) | **계획** |
| 언어 표시 글자 | `ime-session/src/indicator.rs` | **있음(공통)** | 공통 | 공통 |
| 표시 글꼴 | `frontend-wayland/src/font.rs`, `frontend-tsf/src/window.rs` | **있음** 언어마다 Noto Sans CJK의 지역 글꼴 등 | **있음** Malgun Gothic, Yu Gothic UI, Microsoft YaHei UI·JhengHei UI | **계획** OS의 CJK 글꼴 |
| 시스템 색 | `ime-session/src/theme.rs`, `frontend-tsf/src/theme.rs` | **있음** `kdeglobals`(실제 화면 미확인) | **있음** 레지스트리와 고대비 설정(실제 화면 미확인) | **계획** |
| 커서 옆 상태 박스 | `frontend-wayland/src/panel.rs`, `frontend-tsf/src/indicator.rs` | **있음** (K1 보고) | **있음** (W6 보고) | 쓸지 정하지 않음 |
| 상시 언어 표시 | `crates/easime/src/tray.rs`, `frontend-tsf/src/langbar.rs` | **있음** 트레이 아이콘(T1·T2 대기) | **있음** 작업 표시줄의 입력 모드 단추(W19 보고) | **계획** 메뉴 막대 입력 소스 |
| 클립보드 기록 | `frontend-wayland/src/clipboard.rs`, `ime-session/src/clipboard.rs` | **있음** `ext-data-control-v1`(실제 KDE 미확인) | 없음 | 없음 |
| 등록 | `data/easime.desktop`, `frontend-tsf/src/registration.rs` | **있음** KWin 가상 키보드 | **있음** TSF DLL 등록(`regsvr32`, MSI) | **계획** `~/Library/Input Methods` |
| 설정 앱 | `settings/` | **있음** `settings/kde` (Kirigami) | **있음** `settings/windows` (WinUI 3, W16 보고) | **계획** SwiftUI |
| 패키지 | `crates/easime/Cargo.toml`, `packaging/windows` | **있음** `.deb`, `.rpm` | **있음** MSI와 `setup.exe`(런타임 없는 PC는 W17 미시험) | **계획** `.pkg` |
| 어댑터 테스트 | `frontend-wayland/tests/`, `frontend-tsf/tests/` | **있음** 가짜 KWin | **있음** 실제 TSF + 모의 앱, 등록·DLL 검사 | **계획** 새 방법 필요 |

- **설정 변경 감지**: 설정 파일이 심볼릭 링크이면 Linux는 가리키는 폴더도 감시한다. Windows에서 감시자를 두지 않는 것은 DLL이 앱마다 들어가기 때문이다.
- **Windows 사전 폴더**: 사용자 폴더를 먼저 읽는다. 설치된 사전은 DLL 옆에서 찾으므로 설치 위치를 바꿔도 따라간다. `loader.rs`의 Windows 시스템 폴더 규칙(`%ProgramW6432%\easime\dictionary`)은 텍스트 서비스가 쓰지 않는다.
- **시스템 언어**: Linux에서 C/POSIX 로케일이면 `LANGUAGE`를 무시한다. Windows는 CI에서 호출이 되는 것만 확인했고 한국어·일본어 Windows에서의 결과는 기록이 없다. macOS는 선호 언어 API가 필요하다.

설정 앱은 OS마다 따로 만들지만 **같은 설정 파일과 같은 페이지 구성**을 쓴다. 설정 앱을 코어에 합치지 않는다.

## OS 사이의 동작 차이와 지침

제품 결정(전체 창 공통 입력 상태, 한/영 키와 오른쪽 Alt 탭 기본, 키보드 중심)은 OS가 달라도 유지한다. 구현은 OS에 맞게 다르다([DESIGN.md](../DESIGN.md) 6절: 보존할 것은 정보의 의미와 행동 결과다).

| 차이 | 지침 |
|---|---|
| 프로세스 구조(데몬 하나 / 앱마다 DLL) | 전체 공통 상태를 OS에 맞는 방법으로 지킨다. 코어는 프로세스 하나가 `Session` 하나를 가진다고만 가정한다 |
| 키 반복 | OS가 해 주면 어댑터는 반복하지 않는다. 코어는 반복을 알지 못한다. 전환 키를 누르고 있어 오는 반복은 전환이 아니다 |
| 먹은 키를 나중에 다시 보내기 | 할 수 있는 OS(Wayland)는 오른쪽 Alt 누름을 붙들었다가 다른 키가 오면 다시 보낸다. 없는 OS(TSF)는 누름을 통과시키고 탭의 뗌만 먹는다 |
| 키를 가져갈지 먼저 묻는 OS | 엔진의 `wants_key`·`takes_key`로 답한다(아래) |
| 후보창을 띄울 수 없을 때 | 변환을 되돌려 보이지 않는 선택이 일어나지 않게 한다(Windows는 `Typist::candidates_not_shown`) |
| 전환 키로 쓸 수 있는 키 | `KeyRole`로 추상화했다. 키가 없는 OS는 설정 선택지와 기본값을 제품 결정으로 정한다 |
| 상태 표시 방법 | 정보(현재 언어)는 같고 표현(박스, 트레이, 메뉴 막대)은 OS를 따른다 |
| 글꼴과 글자꼴 | 언어별 지역 글자꼴 원칙(DESIGN.md 6절)은 같고 글꼴 이름은 OS별이다 |
| 사전과 설정 위치 | OS의 관례를 따른다(위 표). 코드는 `Os`를 인자로 받아 어느 OS에서든 테스트한다 |

`InputEngine::wants_key`와 `takes_key`는 부작용 없이 답한다. `wants_key`의 `false`는 "이 키로 `process_key`는 아무것도 하지 않는다"는 약속이고, `true`는 넉넉해도 된다. `takes_key`는 `process_key`가 키를 먹는지를 정확히 답한다. `wants_key`이면서 `takes_key`가 아닌 키(음절 뒤의 Space 등)는 프런트엔드가 물을 때 조합을 확정하고 넘긴다. `ime_core::contract`가 모든 엔진을 시험한다.

## 새 OS 어댑터를 만들 때

1. 위의 **계약** 11개를 구현한다. 코어에 OS 코드를 넣지 않는다. 코어가 부족하면 코어를 고치고 모든 OS의 CI를 통과시킨다.
2. 키 코드 표와 `toggle_role`에 해당하는 분류를 만든다. 오른쪽 Alt 판정이 AltGr과 섞이지 않는지 시험한다.
3. 설정 파일 감시, 사전 위치, 시스템 언어 읽기를 그 OS의 방법으로 채우고 이 문서의 **OS 의존 항목 목록**을 고친다.
4. 코어 테스트가 그 OS의 CI에서 통과하는 것과, 그 OS에서 설치하고 실제로 입력하는 것을 **구분해서 기록한다**. 앞의 것이 뒤의 것을 대신하지 않는다([status.md](status.md), DESIGN.md 8절).
5. 한·일·중 가운데 시험한 언어와 앱을 따로 적는다. 한 언어의 성공을 다른 언어의 검증으로 세지 않는다.
