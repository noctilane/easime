# easime 개발 방법: 빌드, 실행, 시험, CI

기본 검사(`cargo fmt`·`clippy`·`test`)의 명령은 [AGENTS.md](../AGENTS.md)에 있다. 실제 데스크톱에서 시험하는 절차와 결과는 [KDE](testing/kde.md)·[Windows](testing/windows.md) 시험 문서를 따른다.

## 개발 모드로 KWin에서 시험하기 (사용자 환경을 바꾸므로 사용자가 직접 실행)
```sh
./scripts/install-dev.sh     # release 빌드 + ~/.local/share/applications/easime.desktop 등록 + 아이콘(~/.local/share/icons/hicolor)
```
1. 시스템 설정 → 키보드 → 가상 키보드 → easime 선택 → 로그아웃/로그인
2. 로그: `~/.local/state/easime/easime.log`
3. 문제가 생겨 입력이 안 되면 같은 화면에서 원래 항목(Plasma Keyboard 등)을 고르거나
   `kwriteconfig6 --file kwinrc --group Wayland --key InputMethod ""` 후 재로그인
- 원래 `kwinrc [Wayland] InputMethod` 값: `/usr/share/applications/org.kde.plasma.keyboard.desktop` (복구용으로 기억할 것)
- 데몬만 설치한다. 일본어·중국어 변환까지 시험하려면 `sh scripts/build-dictionary.sh all`로 만든 `target/dictionary/`의 파일을 `~/.local/share/easime/dictionary/`에 둔다.

## 참고
- Rust 툴체인: `rustup` stable (cargo 1.99.1 확인)
- Git: 기본 브랜치 `main`, 원격 `origin` = GitHub 공개 저장소 `noctilane/easime`
- Linux 빌드 의존성: 메인 워크스페이스는 `libxkbcommon-devel`(Fedora) 또는 `libxkbcommon-dev`(Debian·Ubuntu). 설정 창은 아래 절에 있다.
- 유니코드: 한글 음절 U+AC00–U+D7A3, 호환 자모 U+3131–U+318E, 히라가나 U+3040–U+309F, 가타카나 U+30A0–U+30FF
- Mozc: https://github.com/google/mozc (BSD-3-Clause, OSS 사전은 `src/data/dictionary_oss`)

## 설정 창 (settings/kde)
메인 워크스페이스와 별개의 cargo 프로젝트다. Fedora 의존성: `gcc-c++`, `qt6-qtbase-devel`, `qt6-qtdeclarative-devel`, `kf6-kirigami`, `kf6-kirigami-devel`, `kf6-qqc2-desktop-style`.
```sh
cargo run   --manifest-path settings/kde/Cargo.toml                      # 설정 창 열기
cargo test  --manifest-path settings/kde/Cargo.toml                      # 모델·표시값 단위 테스트 (화면 없음)
mkdir -p /tmp/shots
QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software \
  settings/kde/target/debug/easime-settings --screenshots=/tmp/shots     # 모든 페이지를 열어 PNG로 저장하고 종료
```
설정 창은 실제 설정 파일(`~/.config/easime/config.toml`)을 바로 고치고, `--screenshots`도 컨트롤을 눌러 값을 바꾼다. "입력기로 사용하기"는 `~/.config/kwinrc`를 바꾼다. 시험할 때는 `XDG_CONFIG_HOME`을 임시 폴더로 바꿔 둔다(`XDG_CURRENT_DESKTOP=KDE`로 KDE 세션인 척할 수 있다).
Kirigami가 없는 환경에서는 빌드와 단위 테스트까지만 되고 화면은 열리지 않는다. 그 경우 화면 검증은 CI의 `settings` 잡(Fedora 컨테이너)이 맡는다.

### 설정 창의 표시 언어와 번역
표시 언어는 시스템 언어를 따르고, 시험할 때는 `--ui-language=ko|en|ja|zh-Hant|zh-Hans`(또는 `LANGUAGE=ja`)로 바꾼다.
```sh
cargo run --manifest-path settings/kde/Cargo.toml -- --ui-language=ja
python3 settings/kde/tests/check_translations.py          # 번역표와 QML 문구 대조 (Qt 필요 없음)
QT_QPA_PLATFORM=offscreen /usr/lib64/qt6/bin/qmltestrunner -input settings/kde/tests/tst_tr.qml   # 언어 선택 로직
```
화면의 문구는 `Tr.t("한국어 원문")`으로 쓰고, 같은 원문을 `settings/kde/qml/tr.js`의 표에 네 언어로 넣는다(원문을 고치면 표의 키도 고친다). Windows 설정 앱도 같은 표를 쓴다. 한국어 외의 번역은 원어민이 검토하기 전까지 초안이다.

## Windows 설정 앱 (settings/windows)
Rust + `windows-reactor`로 만든 별도 cargo 프로젝트다. 실행하려면 Microsoft의 Windows App Runtime(2.4 이상)이 설치되어 있어야 한다: `pwsh packaging\windows\runtime.ps1 -Install`(Microsoft에서 받아 서명을 확인하고 설치). 없으면 앱이 Microsoft의 설치 안내를 띄운다. 런타임을 함께 배포하지 않는 이유는 [decisions.md](decisions.md)의 "Windows 설치 파일 형태".
```sh
cargo run  --manifest-path settings/windows/Cargo.toml -- --ui-language=ja    # Windows에서 창 열기
cargo test --manifest-path settings/windows/Cargo.toml                         # 번역(어느 OS에서나)
cargo clippy --manifest-path settings/windows/Cargo.toml --target x86_64-pc-windows-msvc --all-targets -- -D warnings   # Linux에서 타입 검사만
pwsh settings\windows\tests\open-window.ps1 -Exe settings\windows\target\debug\easime-settings.exe   # 다섯 언어로 열어 PNG로 저장
```
화면의 한국어 문자열은 모두 공유 번역표에 있어야 한다(`tr.rs`의 테스트와 `check_translations.py`가 확인한다).

## 패키지 만들기

### Linux (배포판 컨테이너에서)
Qt가 있는 Fedora(`.rpm`)나 Debian 13(`.deb`)에서 만든다. CI(`packages.yml`)와 같은 순서다. 패키지의 내용과 대상 배포판은 [linux-kde.md](implementation/linux-kde.md)의 "패키지".
```sh
sh scripts/build-dictionary.sh all                                    # 일본어(Mozc)와 중국어 사전(내려받기, 체크섬 확인). sample은 시험용이라 패키지에 넣지 않는다
cargo build --release --locked -p easime
cargo build --release --locked --manifest-path settings/kde/Cargo.toml
cargo generate-rpm -p crates/easime     # Fedora: target/generate-rpm/easime-*.rpm  (cargo install cargo-generate-rpm)
cargo deb -p easime --no-build          # Debian: target/debian/easime_*.deb        (cargo install cargo-deb)
```
배포판이 요구하는 패키지 이름은 `crates/easime/Cargo.toml`의 `depends`/`requires`에 있다.

### Windows 설치 프로그램
Windows에서만 된다. 설치 프로그램이 무엇을 담고 무엇을 하는지는 [windows.md](implementation/windows.md)의 "설치 프로그램".
```powershell
# 준비 (한 번)
dotnet tool install --global wix --version 5.0.2
rustup target add i686-pc-windows-msvc                # 32비트 프로그램용 DLL
sh scripts/build-dictionary.sh all                    # Git의 bash에서. target\dictionary에 사전이 있어야 한다

pwsh packaging\windows\build.ps1                      # target\easime-<버전>-x64.msi 와 target\easime-setup-<버전>-x64.exe

# 시험은 컴퓨터를 바꾼다(설치·제거). CI 러너나 가상 머신에서만 실행한다.
pwsh packaging\windows\build.ps1 -Version 0.0.1 -OutDir target\upgrade-test
pwsh packaging\windows\runtime.ps1 -Install           # Microsoft의 Windows App Runtime (설정 앱용)
pwsh packaging\windows\test.ps1 -Msi target\easime-<버전>-x64.msi -OldMsi target\upgrade-test\easime-0.0.1-x64.msi
pwsh packaging\windows\open-setup.ps1 -Msi target\easime-<버전>-x64.msi -Setup target\easime-setup-<버전>-x64.exe   # 다섯 언어의 설치 창을 열어 사진을 남긴다(설치하지 않음)
pwsh packaging\windows\test-setup.ps1 -Setup target\easime-setup-<버전>-x64.exe   # 런타임이 없는 PC에서
```
네트워크를 제한한 환경에서는 `www.nuget.org`와 `globalcdn.nuget.org`(WiX 확장), `aka.ms`와 `download.microsoft.com`(런타임 설치 파일)에 닿아야 한다.

**실제 PC에서 설치하고 살펴보기** (릴리스 파일이나 CI의 `easime-windows-installer-<commit>` 아티팩트, 또는 위처럼 만든 파일. 시험 절차는 [Windows 시험 절차서](testing/windows.md)):
```powershell
msiexec /i easime-<버전>-x64.msi                    # 설치 창이 Windows의 언어로 뜬다. 키보드 기능이 기본으로 켜져 있다
msiexec /i easime-<버전>-x64.msi TRANSFORMS=:1041   # 언어를 정해서: 1033 영어는 생략, 1042 한국어, 1041 일본어, 1028 번체, 2052 간체
.\easime-setup-<버전>-x64.exe /lang 1041            # setup.exe도 같은 번호로 정한다
msiexec /i easime-<버전>-x64.msi /l*v install.log   # 무엇이 일어났는지 기록
```
- 문제가 생기면 `%LOCALAPPDATA%\easime\easime.log`(설치가 켠 결과: `setup: enable under 0412: done` 또는 `setup: enable FAILED: 이유`)와 `install.log`를 본다.
- easime를 손으로 켜고 끄기(관리자 권한 없이, 현재 사용자만): `rundll32 "C:\Program Files\easime\easime_tsf.dll",EnableForCurrentUser`(한국어 아래에 켠다) / `...,DisableForCurrentUser`(모든 언어 아래에서 끈다).
- 제거: 설정 → 앱에서 easime를 지우거나 `msiexec /x easime-<버전>-x64.msi`. easime 키보드와 Windows 등록이 함께 사라지고, 한국어를 비롯한 언어는 목록에 남는다.
- 설치 창에서 키보드 기능을 끄면 등록만 되고(다른 사용자도 쓸 수 있게) 현재 사용자의 언어 목록은 그대로다.

## CI 구성

`main`에 푸시하면(그리고 풀 리퀘스트, 수동 실행에서) `.github/workflows/ci.yml`이 돈다. 실패한 `main` CI는 다른 일보다 먼저 고친다. 초록은 자동 검증이 통과했다는 뜻이며 실제 데스크톱·PC에서 쓸 수 있다는 뜻이 아니다([status.md](status.md)).

| 잡 | 무엇을 하나 |
|---|---|
| Linux (whole workspace) | 전체 워크스페이스 `fmt`·`clippy -D warnings`·`test` (가짜 KWin, D-Bus 위의 트레이 포함) |
| OS-independent crates (macOS, Windows) | 포터블 크레이트의 `clippy`·`test`. Windows에서는 텍스트 서비스 DLL도 시험한다 |
| Text service, 32-bit (Windows) | 텍스트 서비스를 32비트 DLL로 빌드하고 32비트 프로그램으로 시험 |
| Windows installer (MSI, text service) | 사전과 MSI·`setup.exe`를 만들고, 설치·사용·업그레이드·제거를 시험 |
| Windows setup.exe (runtime from Microsoft) | 런타임이 없는 새 러너에서 `setup.exe` 설치·제거·재설치 |
| Settings app (Windows, WinUI 3) | 설정 앱을 빌드하고 다섯 언어로 열어 UI 자동화로 읽고 저장 |
| Settings window (KDE, Fedora) | Fedora 컨테이너에서 실제 Kirigami로 모든 페이지를 열고 조작 |
| Linux packages (`packages.yml`) | 사전 → `.rpm`·`.deb` → clean 컨테이너에 설치해 시작 → 한 아티팩트로 묶기 |

아티팩트: `easime-linux-packages-<commit>`, `easime-windows-installer-<commit>`(MSI와 `setup.exe`), `settings-window-pages`, `settings-app-windows`. 30일 동안 남으므로 관찰한 것 가운데 중요한 것은 문서에 글로 남긴다.

- 의존하는 Rust 라이브러리를 바꾸면 `python3 scripts/crate-licenses.py`로 `THIRD_PARTY_CRATES.md`를 다시 만든다. Linux 잡이 이 목록과 설치 창 문구(`packaging/windows/check-texts.py`)를 확인한다.
- 포터블 크레이트의 시험에 경로나 구분자를 하드코딩하면 Windows에서 걸린다.
- Windows 설치·32비트 잡에는 시간 제한이 있다. WiX 확장을 잘못 받으면 무한정 걸린 적이 있어서 넣었다.
- Windows 러너에는 Windows App Runtime이 staged로만 있다. 설정 앱을 열려면 Microsoft 설치 파일로 등록해야 한다(`packaging/windows/runtime.ps1 -Install`).

### 릴리스
태그 `v*`를 푸시하면 `release.yml`이 Linux 패키지를 CI와 같은 흐름으로 만들고, Windows 설치 파일은 **그 커밋의 통과한 CI**에서 가져와 GitHub Releases에 함께 올린다. 태그는 사용자가 정한다. 순서:

1. 세 버전(`Cargo.toml`, `settings/kde/Cargo.toml`, `settings/windows/Cargo.toml`)을 맞추고 릴리스 설명 `docs/releases/<태그>.md`를 쓴다.
2. `main`의 CI가 통과한 뒤 `release.yml`을 손으로 실행해 본다(workflow_dispatch: 공개만 빼고 다 한다).
3. 그 커밋에 태그를 붙여 푸시한다. 버전이 태그와 다르거나 설명이 없거나 CI가 통과하지 않은 커밋이면 공개 전에 멈춘다.
