# easime 아키텍처와 플랫폼별 연결 방식

플랫폼 프로토콜, crate 구성, 핵심 trait, 설정 앱과 패키지의 구조를 다룬다. 계획인 것(GNOME, macOS, XIM)은 항목마다 표시한다.

- **무엇이 모든 OS 공통 코어이고 무엇이 OS마다 다른지**: [platforms.md](platforms.md)
- 무엇이 어떻게 구현되어 있는지: [공통 코어](implementation/core.md), [KDE](implementation/linux-kde.md), [Windows](implementation/windows.md)
- 어디까지 확인했는지: [status.md](status.md)

## 플랫폼별 연결 방식
### Linux — KDE Plasma 6 (Wayland) ★ 최우선, 사용자의 주 환경 (Fedora, Plasma 6.8.x) — 구현됨
- KWin이 실행하는 Wayland input method 프로그램: `zwp_input_method_v1` (+ 키보드 grab)
- 후보창과 커서 아래 상태 박스는 `zwp_input_panel_v1`의 panel surface (KWin이 커서 근처에 배치)
- 앱 쪽은 KWin이 `text-input-v1/v2/v3`로 중계 → GTK/Qt/Firefox/Chromium(Wayland 모드)
- 등록: 시스템 설정 → 키보드 → 가상 키보드 (`.desktop`에 `X-KDE-Wayland-VirtualKeyboard=true`)
- Electron/Chromium: Wayland 모드 + `--enable-wayland-ime` 등 플래그가 필요하다. 설정 창에서 안내하는 것은 계획이다.
- **XWayland 앱 (게임, Wine, Steam, 일부 IDE) — 계획(아직 없음)**: 데몬 안의 **XIM 서버**(`x11rb`)로 대응 (`XMODIFIERS=@im=easime`)

### Linux — GNOME (Wayland) — 계획
- GNOME(Mutter/GNOME Shell)은 외부 입력기용 Wayland 프로토콜을 지원하지 않고 **IBus D-Bus 프로토콜만** 사용한다.
- 계획: ibus 패키지를 쓰지 않고 **IBus 호환 D-Bus 서비스를 easime가 직접 구현**한다 (`frontend-ibus`).
  착수 전에 GNOME Shell이 IBus 주소를 찾는 방식과 필요한 인터페이스 범위를 조사한다 (조사 필요).
- GNOME에는 기본 트레이가 없으므로 상태 표시는 GNOME 자체 입력 소스 표시기와 커서 아래 박스에 의존한다.
- wlroots 계열(Sway, Hyprland)은 `input-method-v2`를 쓰므로 필요하면 나중에 추가할 수 있다.

### Windows — 구현됨
- **TSF(Text Services Framework)** 텍스트 서비스: `windows` crate로 COM 인터페이스를 구현하고 `cdylib` DLL로 빌드한다(64비트와 32비트). 프로필 하나를 한국어 아래에 등록하고 그 안에서 언어를 바꾼다.
- DLL은 각 앱 프로세스에 로드된다. "전체 공통 입력 상태"는 세션 내 공유 메모리로 지킨다.
- 조합은 TSF composition과 표시 속성(밑줄)으로, 후보창과 상태 박스는 Win32(GDI) 창으로 그린다. 후보를 직접 그리는 앱에는 `ITfCandidateListUIElement`로 목록을 넘긴다. 상시 표시는 TSF 언어 바 항목(작업 표시줄의 입력 모드 단추)이다.

### macOS (마지막) — 계획
- **InputMethodKit**: Objective-C/Swift 껍데기 + Rust 정적 라이브러리, `~/Library/Input Methods`에 `.app` 번들 설치
- 상태 표시는 OS 메뉴 막대의 입력 소스 메뉴를 사용한다.
- 배포: `.pkg`. 일반 배포에는 Apple 개발자 계정(서명, 공증)이 사실상 필요하다.

## 아키텍처
Cargo workspace. **언어 엔진은 OS 독립**, 프론트엔드와 설정 앱은 OS별로 둔다.

```
crates/
  ime-core/              공통 타입, InputEngine trait, LanguageSwitcher, CandidateList
  ime-session/           모든 프런트엔드가 쓰는 Session: 엔진 구성, 언어 전환, 전환 키 판정, 사전 공유
  engine-hangul/         한글 조합, 한자·기호 변환
  engine-japanese/       로마자 → 가나, 사전 기반 변환, 사전 로더
  engine-chinese/        병음 → 간체 / 번체 (두 입력 언어), 사전 로더
  easime-dict-tool/      Mozc 사전과 병음 단어 목록 → easime 이진 사전
  easime-config/         설정 스키마, TOML 읽기/쓰기, OS별 경로
  easime-settings-model/ 설정 앱이 보여 주는 값과 저장 규칙 (UI 툴킷 없음)
  easime-cli/            터미널 데모
  frontend-wayland/      KWin input-method-v1 (Linux)
  frontend-tsf/          Windows TSF DLL (모듈별 설명: implementation/windows.md)
  easime/                Linux 데몬 바이너리 (Wayland 프런트엔드 + 트레이), .deb/.rpm 메타데이터
settings/                메인 워크스페이스와 별개의 cargo 프로젝트들
  kde/                   Linux 설정 앱: Rust + cxx-qt + QML + Kirigami
  windows/               Windows 설정 앱: Rust + windows-reactor (WinUI 3)
packaging/windows/       WiX 5: MSI, setup.exe 번들, 설치 시험 스크립트
data/                    .desktop 파일, 아이콘, 제3자 사전 데이터와 LICENSE
scripts/                 사전 만들기, 개발용 설치, 진단
```

계획(아직 없음): `easime-ffi`(Swift용 바인딩, UniFFI 검토), `frontend-xim`(XWayland), `frontend-ibus`(GNOME), macOS의 설정 앱·InputMethodKit 껍데기·`.pkg`.

### 핵심 trait (`ime-core`)
- `trait InputEngine`: `process_key(KeyEvent) -> EngineOutput`, `wants_key`·`takes_key`(부작용 없이 묻는다), `withdraw_candidates`(후보창을 띄울 수 없을 때), `reset`, `flush() -> String`
- `EngineOutput { commit, preedit, candidates: Option<CandidateList>, notice: Option<CandidateNotice>, handled }`
- **후보 목록은 처음부터 API에 있다** (일본어·중국어 필수, 한국어 한자 변환에도 사용).
- preedit는 하이라이트 구간(segment)과 커서 위치를 표현할 수 있다 (일본어 문절 변환 대비).
- `KeyEvent`는 OS 독립 표현이다 (keysym/가상 키 코드 → 공통 키 enum 변환은 각 프론트엔드가 담당).

## 설정 GUI — OS별 네이티브
모든 설정 앱은 같은 설정 파일(`easime-config`), 같은 페이지 구성, 같은 저장 규칙(`easime-settings-model`)과 같은 번역표(`settings/kde/qml/tr.js`)를 쓴다. 바뀐 설정은 재시작 없이 다시 읽힌다.

- **Linux (KDE Plasma 6)**: Rust + cxx-qt (Qt 6) + QML + **Kirigami**. Plasma 시스템 설정과 똑같이 보이고 동작해야 한다. 단독 앱이고, 나중에 KCM으로 옮길 수 있게 만든다. GNOME에서도 동작은 해야 한다.
  - `src/activation.rs`: 입력기 선택(kwinrc)과 되돌리기. `src/view.rs`: QML이 묶는 값. `src/backend.rs`: cxx-qt QObject(`EasimeSettings`, QML 싱글톤). `src/fonts.rs`: 글꼴 확인. `qml/`: 페이지마다 파일 하나.
- **Windows**: **WinUI 3**, Rust + `windows-reactor`(windows-rs의 Rust용 WinUI 3 라이브러리). Windows App Runtime은 설치된 Microsoft 프레임워크 패키지를 쓴다. 결정: [decisions.md](decisions.md) "Windows 설치 파일 형태"
  - `src/app.rs`: NavigationView와 페이지, 메시지마다 공유 모델로 저장. `src/tr.rs`: 번역표를 빌드 때 읽는다. 입력기 켜기 화면은 없다(설치 프로그램 몫).
- **macOS**: **SwiftUI** (계획)

페이지 목록과 고급 설정은 [linux-kde.md](implementation/linux-kde.md)의 "설정 창"에 있다. 초보자용과 전문가용을 나누는 것이 목표이고, 단기에는 전문가용만 만든다(2026-11-07 결정).

## 패키징과 배포
- **Linux**: 배포판당 패키지 하나(`.rpm`, `.deb`): [linux-kde.md](implementation/linux-kde.md)의 "패키지".
- **Windows**: MSI(WiX 5)와, Windows App Runtime이 없을 때만 Microsoft에서 받아 설치하는 번들 `setup.exe`: [windows.md](implementation/windows.md)의 "설치 프로그램".
- **macOS**: `.pkg` (서명/공증, 계획)
- 두 OS 모두 실제 사전을 `scripts/build-dictionary.sh all`로 만들어 넣고, CI가 깨끗한 환경에 설치해 본 파일을 릴리스에 올린다. 만드는 법과 릴리스 순서는 [development.md](development.md).
- 메인 워크스페이스의 crate는 버전 하나를 공유하고, 별개 프로젝트인 두 설정 앱의 버전도 같게 맞춘다(릴리스 워크플로가 확인).
