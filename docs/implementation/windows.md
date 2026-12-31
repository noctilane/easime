# Windows 구현 현황

기준: 2026-12-31. 한눈에 보는 현황은 [status.md](../status.md), 코어와 OS 어댑터의 경계는 [platforms.md](../platforms.md), 실제 PC의 시험 절차와 결과는 [Windows 시험 절차서](../testing/windows.md)에 있다.

아래에서 "CI"는 GitHub Actions의 실제 Windows에서 실제 TSF와 Windows Installer를 쓰되, 응용 프로그램은 TSF 규칙을 지키는 가짜(창과 문서)로 흉내 낸 시험이다. 메모장·브라우저·메신저·게임의 결과가 아니다. "보고"는 형님이 실제 PC에서 써 보고 알려 준 것이고, 대부분 앱과 Windows 버전 같은 상세는 기록이 없다.

## 구성 요소와 상태

모두 구현되어 있다. W 번호는 시험 번호다.

| 구성 요소 | CI | 실제 PC |
|---|---|---|
| 키 입력 해석(`keys`), 키 처리(`typing`) | 모든 OS에서 단위 시험 | W2–W5, W7–W9 문제 없음 보고 |
| 한국어 타자(조합·확정·삭제·전환) | 가짜 응용 프로그램 | W1–W11 문제 없음 보고 |
| 일본어(가나, Space로 사전 변환) | 가짜 응용 프로그램 | W14 문제 없음 보고 |
| 중국어 병음(간체·번체, 치는 동안 후보창) | 가짜 응용 프로그램 | W27 대기 |
| 한국어 한자 후보창 | 위치·밑줄·숫자 선택 | W13 문제 없음 보고 |
| 한국어 자음 기호(자음 뒤 한자 키) | 가짜 응용 프로그램(오른쪽 Ctrl 탭으로 열어 고르기) | W13 실패 보고 뒤 고침, 재확인 대기 |
| 오른쪽 Ctrl 단독 탭으로 한자·기호 열기 | 가짜 응용 프로그램 | 미확인 |
| 후보창 마우스 클릭 | 자체 창 클릭 | W25 해결 보고 |
| 후보를 직접 그리는 앱에 넘기는 TSF UI 요소 | 직접 그리겠다고 답하는 가짜 앱 | 시험하지 않음(W15) |
| 조합 밑줄 | 응용 프로그램 쪽에서 밑줄을 읽음 | W1·W14 문제 없음 보고 |
| 모드 상자 | 위치, 시간이 지나거나 타자를 시작하면 사라짐 | W6 문제 없음 보고 |
| 모드 상자·후보창의 시스템 색·강조색·고대비 | 색 대비 4.5:1 이상 | 미확인 |
| 작업 표시줄의 입력 모드 단추 | 항목·글자·툴팁·클릭·메뉴·전환 따라가기 | W19 문제 없음 보고 |
| Windows 설정의 옵션 진입(`ITfFnConfigure`) | 서비스가 답하는지 | Windows가 옵션 단추를 보이지 않는다(W21) |
| 옛 인터페이스 프로그램(Excel): 한국어 | 가짜 응용 프로그램 | W22 정상 보고 |
| 옛 인터페이스 프로그램: 일본어 읽기를 easime 창에 표시 | 가짜 응용 프로그램 | W24 해결 보고 |
| 옛 인터페이스 프로그램: Windows 키보드 자동 전환 | 규칙 단위 시험, 실제 TSF의 프로필 관리자로 한국어 ↔ 일본어 | W26 대기 |
| 응용 프로그램 사이 입력 언어 공유 | 단위 시험, 가짜 응용 프로그램 | 미확인(W10) |
| 32비트 프로그램용 DLL | crate 시험을 32비트로 실행, 설치 시험 | W23 정상 보고(메신저가 32비트인지는 미확인) |
| TSF 등록, 스토어 앱 범주 | 등록 → 레지스트리·TSF 기록 → 제거 | W1·W12 문제 없음 보고 |
| MSI | 설치·업그레이드·제거 전 과정(무인) | 설치해서 입력까지 함, W18은 일부만 확인 |
| `setup.exe` | 런타임이 없는 새 러너 | 런타임 없는 PC는 시험하지 않음(W17) |
| 설정 앱 | 5개 언어로 열고 UI 자동화로 읽고 저장 | W16 문제 없음 보고. 그 뒤에 넣은 고급 설정은 미확인 |

## 어떻게 동작하는가

- **프로세스 구조**: 텍스트 서비스 DLL(`frontend-tsf`의 cdylib. 64비트 `easime_tsf.dll`, 32비트 프로그램용 `easime_tsf32.dll`)이 응용 프로그램마다 로드되고, 코어(`ime-session` 등)는 그 DLL에 정적으로 링크된다. 그래서 `Session`은 프로세스마다 하나다.
- **앱 사이 입력 언어 공유**(2026-12-22 결정, 기본 켬): 현재 언어와 마지막 언어를 세션 내 공유 메모리(`shared_mode`, `Local\easime-input-mode-v1`)에 둔다. 다른 앱에서 바꾼 언어는 포커스가 옮겨 오거나 다음 키를 칠 때 따르며, 조합 중에는 바꾸지 않고 모드 상자도 띄우지 않는다. 공유 메모리를 열 수 없는 앱(예: AppContainer가 막는 경우)이나 설정에서 끈 경우에는 앱마다 따로다.
- **프로필 하나**(사용자 결정, [decisions.md](../decisions.md)): Windows에는 `easime` 하나로 보이고, 그 안에서 전환 키가 Linux와 같은 방식으로 언어를 바꾼다. 순환은 `profiles::effective_config`가 설정에서 만들고, 타자가 되는 언어(`profiles::TYPEABLE`: 한국어, 일본어, 중국어 간체·번체)만 넣는다. 비면 한국어, 사용자가 일부러 하나도 고르지 않았으면 영어만이다. 작업 표시줄의 Windows 언어 표시는 일본어를 쳐도 한국어로 남는다(키보드 자동 전환이 일어난 프로그램은 예외).
- **키 처리**: TSF는 키를 가져갈지 먼저 묻는다(`OnTestKeyDown`). `typing::Typist`(Windows API 없음)가 `OnTestKeyDown`과 `OnKeyDown`에 답하며, "가져간다"고 한 키만 정확히 먹는다. 엔진은 부작용 없이 답하는 `InputEngine::wants_key`(이 키가 내 일인가)와 `takes_key`(이 키를 먹는가)를 갖고, `ime_core::contract`가 모든 엔진을 시험한다. TSF 쪽(`service.rs`)은 `Typist`의 계획(`Step`)을 편집 세션 안에서 문서에 쓴다.
- **조합을 끝내고 응용 프로그램에 넘길 키**(음절 뒤의 Space·Enter·숫자·단축키): 묻는 단계에서 조합을 확정하고 "안 가져간다"고 답한다(`Typist::finishes_composition`). 가져간다고 답한 뒤 `OnKeyDown`에서 넘기면 옛 입력기 인터페이스를 쓰는 프로그램에서 그 키가 사라진다(W22, 2026-12-04).
- **조합이 바깥에서 끝날 때**: 포커스가 옮겨 가거나 응용 프로그램이 조합을 끝내면 문서의 글자는 그대로 두고 엔진의 사본만 버린다. 커서는 글자 뒤로 옮겨 다음 입력이 덮어쓰지 않게 한다. 문서가 편집을 거부하면 먹으려던 키를 응용 프로그램에 돌려준다.
- **전환 키**: 한/영 키(누르고 있어도 한 번)와 오른쪽 Alt 단독 탭. Shift를 누른 채면 순환의 다음 언어다. TSF는 먹은 키를 나중에 다시 보낼 수 없으므로 오른쪽 Alt의 누름은 응용 프로그램에 그대로 가고 탭의 뗌만 먹는다. Ctrl 또는 Win이 함께 눌린 오른쪽 Alt(AltGr)는 전환이 아니다. 설정에서 Shift+Space, Ctrl+Space, Caps Lock도 켤 수 있다.
- **오른쪽 Ctrl 단독 탭**(`[shortcuts] right_ctrl_hanja`, 기본 켬): 한자·기호 후보를 연다. Ctrl의 누름과 뗌은 먹지 않으므로 Ctrl 단축키는 그대로다.
- **응용 프로그램이 정한 것을 따른다**: 문맥에 "키보드 비활성"(비밀번호 칸)이나 "빈 문맥"(웹 페이지 본문)이 걸려 있으면 전환 키를 포함해 모든 키를 넘긴다. `VK_PACKET`(유니코드 글자로 보내는 키: 원격 데스크톱, 비밀번호 관리자 등)은 키 위치로 읽지 않고, 스캔 코드 없이 온 글자·숫자 키는 가상 키로 읽는다.
- **설정**: 설정 파일은 실행 중에도 따른다(`ConfigReloader`, 키·포커스 같은 일이 있을 때 최대 2초에 한 번 파일 시각을 본다). 설정·로그·사전 경로는 `Os`를 인자로 받는 하나의 코드다.
- **사전**: DLL 옆 `dictionary` 폴더(그 앞에 사용자 폴더)를 첫 변환 때 읽기 전용 메모리 매핑으로 연다.
- **패닉**: 항목마다 잡아 키를 통과시키고 로그에 남긴다. 그래서 `dll` 빌드 프로필은 abort가 아니라 unwind다.

## 화면에 나오는 것

크기는 96dpi 기준이며 화면 배율(per-monitor DPI 스레드에서는 커서가 있는 모니터의 값)과 설정의 크기(작게 0.85, 보통 1, 크게 1.25)를 곱한다. Linux보다 작게 잡은 것은 배율이 곱해져 125–150%에서 과하게 크다는 실제 PC 보고 때문이다(2026-11-09, 줄인 뒤 정상 보고). 테마는 시스템의 밝기·강조색·고대비를 따르거나 설정에서 고른다.

- **모드 상자**(`indicator`, 32px): 사용자가 언어를 바꾸면 커서 바로 아래에 `A`/`한`/`あ`/`中`이 설정한 시간(기본 1초) 동안 뜬다. 전환 키·보조 키가 아닌 키로 타자를 시작하면 바로 사라진다(설정에서 끌 수 있다).
  - 포커스만으로는 뜨지 않고 포커스를 가져가지 않는다.
  - 커서 위치는 TSF `GetTextExt`, 없으면 시스템 캐럿이다. 둘 다 모르는 프로그램(자체 캐럿을 그리는 앱)과 UI 요소만 허용하는 프로그램(`TF_TMF_UIELEMENTENABLEDONLY`)에서는 띄우지 않는다.
  - 글꼴에 글자가 없으면 `KO`/`JA`/`SC`/`TC`를 대신 그린다.
- **조합 밑줄**(`marks`, `display`): 한국어는 가는 실선, 일본어 읽기와 병음은 점선, 변환 중인 부분은 굵은 실선이다. 색은 응용 프로그램이 정한다.
- **후보창**(`candidate`, 내용은 `page`): 커서 바로 아래(자리가 없으면 위)에 Linux와 같은 구성(읽기, 번호와 선택 표시 `>`·배경, 쪽과 키 안내)으로 뜬다. 폭 260–720px, 행 28px, 후보 글자 18px. 한 쪽은 9개이고 설정에서 5–9개로 바꾼다.
  - 글꼴: 한국어 Malgun Gothic, 일본어 Yu Gothic UI, 간체 Microsoft YaHei UI, 번체 Microsoft JhengHei UI.
  - 화면 밖에서 다 그린 뒤 옮긴다. 중국어는 키마다 다시 그리므로 그러지 않으면 깜박인다.
  - 커서 위치를 모르면 앞 창의 왼쪽 위에 띄우고, 그래도 띄울 수 없으면 변환을 되돌린다. 보이지 않는 후보를 확정하지 않기 위해서다.
  - 폭을 넘어 잘린 선택 후보의 전체와 1회 알림(사전·후보 없음)은 안내 줄 위에 줄바꿈으로 보인다. 후보 없이 알림만 있을 때는 TSF UI 요소를 등록하지 않고 자체 창만 띄운다.
  - 후보 줄을 누르면 포커스를 뺏지 않고 바로 확정하고, 휠로 쪽을 넘긴다.
- **TSF UI 요소**(`element`): 전체 화면 게임처럼 후보를 직접 그리는 응용 프로그램에는 목록을 넘기고 easime 창은 띄우지 않는다. 응용 프로그램의 `SetSelection`·`Finalize`·`Abort`는 선택 이동·확정·취소가 된다. 쪽을 바꾸는 `SetPageIndex`는 지원하지 않는다(쪽은 숫자 키가 고르는 범위와 같아야 한다).
- **입력 모드 단추**(`langbar`): 작업 표시줄 알림 영역의 둥근 배지에 `A`/`한`/`あ`/`中`이 보이고, 가리키면 `easime: 한국어` 같은 설명이 뜬다. 왼쪽 클릭은 전환 키와 같고(조합 중인 글자는 먼저 확정), 오른쪽 클릭 메뉴에는 켠 언어와 "easime 설정…"이 있다.
  - TSF의 언어 바 항목(`GUID_LBI_INPUTMODE`, `TF_LBI_STYLE_SHOWNINTRAY`)이고, 트레이에 보이려면 `GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT` 범주 등록이 필요하다.
  - 푸시 단추에는 Windows가 메뉴를 띄워 주지 않고 오른쪽 클릭을 `OnClick`으로만 넘긴다. 그래서 메뉴를 직접 띄운다(`TrackPopupMenu`).
  - 글자는 잉크의 실제 범위를 재서 칸의 0.8(가로 0.88)까지 키운다. 고정 비율로는 작았다(2026-11-10 보고).
- **옵션 진입**(`ITfFnConfigure`): Windows가 텍스트 서비스의 옵션을 열면 설정 앱을 연다. 지금의 Windows 설정 화면은 이 단추를 보여 주지 않지만(W21) 옛 입력 언어 창이 쓸 수 있어 남겨 두었다. 설정 앱은 단추의 메뉴와 시작 메뉴로 연다.
- 스크린 리더 지원과 시스템 글꼴 크기 연동은 없다.

## Excel과 Windows 키보드 언어

Excel의 셀은 옛 입력기 인터페이스(IMM32)를 쓰고, Windows의 다리(CUAS)를 거쳐 easime를 만난다. 이 다리는 **키보드의 열림 상태**와 **easime가 Windows의 어느 언어 아래에서 선택되었는지**에 따라 다르게 움직인다. Word, 메모장, 브라우저처럼 TSF를 쓰는 프로그램에는 아래 문제가 없다.

근거는 Microsoft 문서, 공개 입력기(Mozc, Microsoft SampleIME, saenaru, NavilIME, Weasel)의 소스, 다리를 다시 구현한 ReactOS다. ReactOS는 실제 Windows의 동작을 보증하지 않는다. 코드는 가져오지 않았다(NavilIME·Weasel·ReactOS는 GPL 계열). 시험 결과는 W22, W24, W26에 있다.

### 다섯 가지 문제와 지금의 동작

| 증상 | 이유 | 지금의 동작 |
|---|---|---|
| 한글이 자모 낱개로 들어간다 | 키보드가 닫혀 있으면 다리가 조합을 키마다 끝낸다 | 조합하는 언어에서는 열림·native를 알리고 한글 음절을 중간 글자로 둔다 |
| 日本語 키보드에서 영어·한국어가 반각 가타카나가 된다 | 같은 변환 모드 값의 뜻이 언어마다 다르다 | 日本語 아래에서는 일본어 입력기와 같은 값을 알린다 |
| 日本語 키보드에서 영어만 반각 가타카나가 된다 | 한국어 키보드에서 켜진 가나 잠금이 스레드에 남는다(추정) | 키를 넘기기 전에 가나 잠금을 끈다 |
| 한글 뒤의 첫 Space가 사라진다 | 가져간다고 답한 키를 나중에 넘겼다 | 묻는 단계에서 확정하고 넘긴다(위 "키 처리") |
| 한국어 키보드에서 일본어가 `nいhおn`이 된다 | 한글 한 음절이 아닌 조합은 키마다 끝난다 | 읽기를 easime 창에 보이고 확정된 글자만 쓴다 |

- **입력 모드 알리기**(`mode`, `service`의 `publish_mode`): `GUID_COMPARTMENT_KEYBOARD_OPENCLOSE`와 `GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION`을 시작할 때, 언어가 바뀔 때, 키를 조합하기 직전에 맞춘다. 영어는 닫힘·영숫자(日本語 아래에서는 roman), 나머지는 열림·native(日本語 아래에서는 native·full shape·roman)다.
- **중간 글자**(`fInterimChar`): 조합 중인 한글 한 음절을 선택 영역이 덮게 한다. Microsoft 한국어 입력기와 NavilIME의 방식이며 한국어 키보드 아래에서만 쓴다.
- **가나 잠금**(`mode::kana_locked`, `release_kana_lock`): `VK_KANA`와 `VK_HANGUL`은 같은 번호(0x15)이고 토글은 키보드가 아니라 스레드의 것이다. Mozc도 키마다 끈다. 시스템 설정은 바꾸지 않는다.
- **이어 받기는 통하지 않는다**: 다리가 끝낸 음절을 다음 키에서 이어 받는 방법은 실제 Excel에서 실패했다(W22, 2026-11-11). 그런 문서는 끝난 글자를 되읽을 수 없다.
- **빈 문자열을 GDI 글자 함수에 넘기지 않는다**(`window`): Rust의 빈 문자열은 실제 주소가 아닌 포인터라서 Excel이 죽었다(W24, 2026-12-04).
- **확인하지 못한 것**: 한국어 키보드에서는 왜 첫 Space가 사라지지 않았는지, `nいhおn`에서 조합을 끝내는 것이 다리인지 Excel인지.
- Excel이 셀마다 한/영을 정하는 기능(데이터 유효성의 IME 모드)은 따르지 않는다.

### 읽기를 easime 창에 보이기

다리 문서 + 한국어 키보드 + 한국어·영어가 아닌 언어일 때만이다(`mode::composes_outside`, `typing::plan_outside`; 2026-12-04 결정).

- **다리 문서 판별**(`mode::classify_document`): Chrome·Edge·VS Code·Windows Terminal·Edit/RichEdit 같은 TSF 프로그램도 `TF_SS_TRANSITORY`를 켠다. 이것만 보면 모든 앱이 창 표시로 빠진다(W24의 실패, 2026-12-18). 그래서 `GUID_COMPARTMENT_TRANSITORYEXTENSION_PARENT`와 `ITfDocumentMgr`의 CUAS 플래그(`{A94C5FD2-C471-4031-9546-709C17300CB9}`, 문서에 없는 값)까지 본다.
- **확정**: 임시 조합을 열어 글자를 쓰고 `ShiftStart`로 조합 밖으로 밀어낸 뒤 닫는다. 조합을 열 수 없거나 바로 끝나면 `InsertTextAtSelection`으로 넣는다. 포커스가 옮겨 가면 창에 보이던 읽기를 원래 문서에 쓴다.
- **한계**: 조합 글자가 셀 안에 보이지 않는다. 커서 위치를 모르면 창은 앞 창의 왼쪽 위에 뜬다. 다른 셀을 눌러도 포커스가 바뀌었다고 알려 오지 않으면 읽기가 남아 다음 키에 이어진다.

### Windows 키보드 자동 전환

2026-12-31에 넣었다(`keyboard`가 규칙, `switcher`·`service::fit_keyboard`가 호출). 다리 문서에서 언어를 고르거나 그런 문서로 들어가면, 그 언어의 Windows 키보드 아래에 있는 easime로 옮겨 프로그램이 셀 안에서 조합하게 한다(한국어 0412, 일본어 0411, 간체 0804, 번체 0404. 중국어는 켠 것이 하나면 둘 다 그것). 옮길 수 없으면 위의 창 표시가 폴백이다.

- **사용자가 켠 것만 쓴다**: 설정 앱의 언어 → 고급 설정 "문서 안에 바로 입력하기"가 그 언어 아래의 easime를 켜고 끈다(`registration::set_extra_keyboard`). 기본은 꺼짐이다. 켜면 Windows 언어 목록에 그 언어가 더해질 수 있어 먼저 확인을 받는다. 새 빌드를 설치해도 켠 것은 남는다.
- **사용자를 거스르지 않는다**: Win+Space로 직접 고른 키보드는 easime에서 다른 언어를 고르거나 프로그램에 다시 들어올 때까지 둔다. Windows가 옮겨 주지 않으면 두 번만 해 보고 그만둔다. TSF 프로그램에서는 옮기지 않는다.
- **글자를 잃지 않는다**: 조합이 끝난 뒤에 옮긴다. 옮기는 동안 서비스가 멈췄다 다시 시작하므로 지금 언어, 마지막 언어, 띄울 모드 상자를 새 서비스에 넘겨준다(3초 안의 시작에만).
- 옮기면 작업 표시줄의 Windows 언어 표시도 바뀐다. 영어에서 응용 프로그램에 그대로 넘긴 기호 키가 그 언어의 자판 배열을 따르는지는 W26에서 본다.

## 진단 로그

`%LOCALAPPDATA%\easime\easime.log`에 남고, 1MB를 넘으면 `easime.log.old`로 옮긴다. 평소에는 키와 글자를 적지 않는다. 환경 변수 `EASIME_LOG_KEYS=1`(프로그램을 다시 시작)이나 설정 앱의 일반 → 고급 설정 "키 이벤트 로그"를 켜면 모든 키를 적는다. 되풀이되는 줄(`#n`)은 처음 10번과 그 뒤 횟수가 두 배가 될 때만 적는다.

| 줄 | 뜻 |
|---|---|
| `start in EXCEL.EXE (build …)` | 이 프로그램에서 서비스가 켜졌다. 괄호 안은 빌드의 커밋 |
| `keys: the first key reached easime in this program (document: …)` | 키가 easime에 온다. 다리 문서는 `a legacy IMM32 bridge (CUAS)` |
| `keys: the application asks easime to stay out of the way here (…)` | 비밀번호 칸처럼 응용 프로그램이 입력기를 막았다 |
| `keys: a key of the program's finished the composition while easime was asked about it…` | 묻는 단계에서 확정하고 키를 넘겼다(처음 3번만) |
| `the application ended the composition (#n: 언제; document: …; keyboard …; typing …; n units composed)` | 응용 프로그램이 조합을 끝냈다. 키마다 나오면 낱자로 들어가는 증상이다 |
| `input mode (언제, #n): open 이전 -> 요청, conversion 이전 -> 요청; keyboard …, typing …` | Windows에 알린 입력 모드(16진수, 읽지 못하면 `unread`) |
| `input mode: the kana lock was on under the Japanese keyboard; turned off (#n)` | 가나 잠금을 껐다 |
| `composition: this program uses the old input method interface under a Korean keyboard…` | 읽기를 easime 창에 보인다 |
| `keyboard: 0412 -> 0411 for Japanese` | 키보드 자동 전환. 다음 줄이 Windows의 답 |
| `keyboard: easime is not switched on under the Windows language of …` | 자동 전환이 꺼져 있어 창 표시로 남는다(한 번만) |
| `could not edit the document: …` | 문서가 편집을 거부했다. 단계와 오류 코드가 붙는다 |
| `language bar: click left/right/other …` | Windows가 단추의 클릭을 넘겼다 |
| `options asked for by Windows: opening the settings app` | Windows의 옵션 단추가 눌렸다 |

## 등록

- `DllRegisterServer`/`DllUnregisterServer`(`registration`)가 COM 클래스, 한국어(`0x0412`) 아래의 프로필(고정 GUID, 이름 `easime`), 범주(키보드, 스토어 앱, 표시 속성, 트레이)를 등록한다. 로그인 화면·UAC용 `SECUREMODE`는 보안상 등록하지 않는다. 스토어 앱 안에서는 사용자 폴더의 설정·로그를 쓰지 못할 수 있어 기본값으로 조용히 동작한다.
- **켜는 것은 한국어 아래뿐이다**: DLL의 `rundll32` 내보내기 `EnableForCurrentUser`/`DisableForCurrentUser`(`setup`)가 `InstallLayoutOrTip`으로 한다. 한국어가 사용자 언어 목록에 없으면 Windows가 더한다. 켤 때 예전 시험판의 프로필은 지우고, 사용자가 다른 언어 아래에 켠 easime는 둔다. 끌 때는 모든 언어 아래의 easime를 끄며 언어 자체는 목록에 남긴다.
- **다른 언어 아래에는 보이게만 한다**: "키보드 추가" 목록에서 찾을 수 있게 같은 프로필을 "기본으로 켬"을 끄고 등록한다. 제거하면 모두 지운다.
  - 설치한 사용자의 언어 목록에 있는 언어(2026-11-09 결정, `ListUnderUserLanguages <UserSID>`를 시스템 권한으로 실행).
  - 日本語(0411)·中文(0804·0404)는 언제나(2026-12-31). 설정 앱에서 "문서 안에 바로 입력하기"를 켜려면 먼저 등록되어 있어야 한다.
- **모든 언어 아래 등록(`0xFFFF`)은 쓰지 않는다**: 사용자가 고르지 않은 프로그램에서도 서비스가 켜졌고, 제거할 때 Windows Installer가 그 프로그램들을 닫았다([경위](../records/2026-11-08-windows-plan.md)).

## 설치 프로그램

`packaging/windows`: `build.ps1`이 만들고, `test.ps1`·`open-setup.ps1`·`test-setup.ps1`이 CI에서 시험한다. 만드는 법은 [development.md](../development.md).

- **MSI**(`easime.wxs`): 64비트·32비트 DLL, 일본어 사전(약 36MB)과 중국어 사전(약 2.4MB, 각각 빼고 설치할 수 있는 기능), 설정 앱과 시작 메뉴 "easime", 터미널 데모(`easime-cli.exe`), 앱 아이콘, 라이선스를 담는다. 기본 설치 폴더는 `C:\Program Files\easime`이다.
- **설치 때** 두 DLL을 등록하고(실패하면 설치를 멈추고 되돌린다) 설치한 사용자의 입력 방법에 easime를 켠다. MSI의 설치 창에서는 키보드 기능으로 고를 수 있고, 무인 설치와 `setup.exe`는 기본값(켬)을 따른다. 시스템 PATH에 폴더를 더하는 기능은 기본이 꺼져 있다. 같은 PC의 다른 사용자는 Windows 설정의 "키보드 추가"에서 직접 켠다.
- **제거 때** 그 사용자가 켠 easime를 끄고 Windows 등록을 푼 다음 파일을 지운다. 키보드 기능을 고르지 않고 설치했더라도 같다.
- **업그레이드**는 옛 버전을 먼저 제거하되 끄기와 등록 풀기는 건너뛴다(`UPGRADINGPRODUCTCODE`). 뺐다가 다시 넣으면 한국어가 언어 목록 끝으로 밀릴 수 있다. 같은 버전의 다른 빌드도 이전 것을 대신한다(`AllowSameVersionUpgrades`). 시험 빌드는 버전이 같고 제품 코드만 달라서, 이것이 없으면 설치할 때마다 프로그램 목록에 하나씩 쌓인다(2026-12-03 보고). 고친 빌드를 한 번 설치하면 쌓인 항목도 지워진다. 낮은 버전으로는 설치되지 않는다.
- **사용 중인 프로그램을 닫지 않는다**(사용자 결정, 2026-11-08): `MSIRESTARTMANAGERCONTROL=Disable`로 Restart Manager를 끈다. CI에서는 쓰는 중인 DLL이 `C:\Config.Msi`로 옮겨져 다음 재시작 때 지워지고 새 DLL은 바로 설치되었다. 프로그램은 불러 둔 옛 DLL로 계속 돌았고 재시작 요구는 없었다(종료 코드 0). 제거도 같다.
- **"Files in Use" 창**: 쓰는 중인 프로그램이 있으면 MSI의 설치 창이 목록을 보인다. 기본 문구는 프로그램을 닫으라고 하므로 "[Ignore]를 누르면 닫지 않고 계속한다"는 문구로 바꾸었다. CI는 MSI에 든 문구만 확인하며, 실제 창에서 잘리지 않는지는 확인하지 않았다(W18).
- **`setup.exe`**(번들, `bundle.wxs`): easime MSI를 담는다. 설정 앱에 필요한 Windows App Runtime이 없으면 Microsoft의 공식 설치 파일(2.4, `download.microsoft.com`의 고정 주소, 크기·SHA-512 고정, 116MB)을 받아 먼저 실행한다. easime는 Microsoft 바이너리를 재배포하지 않는다([decisions.md](../decisions.md)).
  - 있는지는 2.4 설치 파일이 남기는 `HKLM\...\AppxAllUserStore\Applications\MicrosoftCorporationII.WinAppRuntime.Main.2_2.4.0.0_x64__8wekyb3d8bbwe` 키로 본다. 런타임이 staged로만 있으면 설정 앱이 열리지 않기 때문이다. 더 새로운 런타임만 있는 PC에서도 2.4를 받으며, 새 런타임은 그대로 둔다.
  - 받은 파일은 설치 뒤 캐시에서 지운다. 제거하면 easime만 지우고 런타임은 남긴다.
- **언어**: 파일 하나에 한국어, 영어, 일본어, 번체, 간체가 모두 들어 있고, 그 밖의 언어에서는 영어다.
  - 자동 선택의 기준이 둘이다. `setup.exe`는 Windows의 표시 언어를 보고(WiX의 코드로 확인, 시험은 `/lang`으로만 함), MSI는 Windows Installer가 사용자의 지역 형식을 본다(CI에서 확인). 둘이 다른 PC에서는 `setup.exe`의 창과, 앱 목록·시작 메뉴에 남는 설명의 언어가 다를 수 있다.
  - 문구는 `loc/<언어>/msi.wxl`과 `setup.wxl`이다. 단추와 진행 문구처럼 MSI에서 흔히 쓰는 것은 WiX의 번역을 쓴다. 한국어 외의 easime 문구는 원어민 검토 전 초안이다.
  - MSI는 언어마다 한 번씩 같은 제품 코드로 만든 뒤, 영어판과의 차이(transform)를 영어판 안에 넣는다(`embed-languages.ps1`). 제품 언어는 모두 1033으로 둔다. 업그레이드가 제품 언어까지 비교하므로, 다르면 다른 언어로 설치한 옛 판을 찾지 못한다.
  - `setup.exe`는 `<언어 번호>\thm.wxl`과 `license.rtf`를 함께 담는다. 언어를 정하려면 `/lang 1042`, MSI는 `TRANSFORMS=:1042`다.
  - 라이선스 화면은 `LICENSE-MIT`에서 만든다. 본문은 영어 그대로이고 앞에 그 언어의 소개가 붙는다.
- **릴리스**: 0.1.0부터 `setup.exe`와 MSI를 올린다. 코드 서명이 없어 SmartScreen 경고가 뜰 수 있다(예상).

## 설정 앱

`settings/windows`(별개의 cargo 프로젝트): Rust + `windows-reactor`(windows-rs의 Rust용 WinUI 3 라이브러리, 0.100), Mica 배경, `NavigationView`. 저장 규칙은 `easime-settings-model`, 문구는 `settings/kde/qml/tr.js`를 KDE 설정 창과 함께 쓴다. 한국어 외의 번역은 원어민 검토 전 초안이다.

| 페이지 | 위쪽 | 고급 설정(접힘) |
|---|---|---|
| 일반 | 설정·로그 파일 위치와 폴더 열기, 다시 읽기, 지원 상태, 사전 상태 | 표시 언어, 내보내기·가져오기, 키 이벤트 로그, 초기화 |
| 언어 | 언어 켜기와 순서 | 시작 언어, 창 간 언어 공유, 문서 안에 바로 입력하기 |
| 단축키 | 전환 키, 전환 방식, 오른쪽 Ctrl 탭, 입력 테스트 | Shift+Space·Ctrl+Space·Caps Lock 전환, F9 한자 |
| 한국어 | Backspace로 지우는 단위 | 자음 기호 입력 |
| 日本語 | 변환 학습, 기록 지우기 | 기본 가나, 문장부호와 자동 확정, 빠른 변환 키 |
| 中文 | 변환 학습, 기록 지우기 | 문장부호 |
| 모양 | 모드 상자와 표시 시간, 테마 | 한 쪽 후보 수, 후보창·상자 크기, 타자 시 즉시 숨김 |

- 한국어 아래의 easime를 켜는 화면은 없다(설치 프로그램이 켠다).
- 왼쪽 목록의 메뉴(햄버거) 단추는 숨겼다. 목록이 늘 펼쳐져 있어 쓸모가 없고, 누르면 화면이 깨졌다(2026-11-10 보고).
- 런타임은 설치된 Microsoft 프레임워크 패키지를 쓴다. 런타임 없이 열면 Microsoft의 설치 안내가 뜬다.

## CI가 확인하는 것

| 잡 | 확인하는 것 |
|---|---|
| `portable`(Windows) | 포터블 크레이트의 `clippy`와 시험, `frontend-tsf/tests`(아래), 키보드 자동 전환 |
| `windows-32bit` | 32비트 DLL을 만들고 `frontend-tsf`와 일본어·중국어 엔진의 시험을 32비트 프로그램으로 실행 |
| `windows-installer` | MSI의 설치·사용·업그레이드·제거(아래). 아티팩트 `easime-windows-installer-<commit>` |
| `windows-setup` | 런타임이 staged로만 있는 러너에서 `setup.exe`로 설치·제거·재설치, 설정 앱 열기 |
| `windows-settings` | 설정 앱을 다섯 언어로 열어 사진을 남기고(사람이 본 적은 없다) UI 자동화로 읽고 저장 |

- **`frontend-tsf/tests`**: `regsvr32` 등록, COM이 레지스트리의 DLL에서 서비스 생성, 실제 TSF 활성화. 가짜 응용 프로그램(`ITextStoreACP`)으로 한국어·일본어·중국어 타자, 밑줄, 후보창, UI 요소, 모드 상자, 입력 모드 단추, 언어 공유, 다리 문서. 러너에는 한국어가 없고 TSF가 설치되지 않은 언어의 프로필 활성화를 거부하므로, 미국 영어 아래의 시험 전용 프로필을 쓴다. 키보드 자동 전환 시험만 사용자 언어에 한국어와 일본어를 더해 실제 프로필로 하고, 문서가 옛 프로그램의 것이라는 점은 흉내 낸다.
- **`windows-installer`**: COM·TSF 등록(64·32비트), 한국어 아래만 켜짐, 다른 언어 아래에는 보이기만 하고 어떤 프로그램도 서비스를 시작하지 않음, 사전 파일, 한국어 기능을 뺀 설치, PATH 옵션, 제거하면 폴더·등록·켠 항목이 사라짐, 업그레이드 뒤 언어 순서 유지, 같은 버전의 다른 빌드가 대신함, 다운그레이드 거부, 다섯 언어 각각의 설치와 지역 형식에 따른 자동 선택, 언어가 다른 판으로의 업그레이드, DLL을 쓰는 프로그램이 업그레이드·제거 뒤에도 살아 있음, 설정 앱이 열려 두 사전을 찾음. 이어서 `setup.exe`와 MSI의 설치 창을 다섯 언어로 열어 문구를 읽고 사진을 남긴다(설치하지 않음).
- **`windows-settings`**: 페이지 목록, 일반 페이지의 설정 파일 위치, 언어 페이지의 전환 순서를 읽고, 日本語 스위치를 누르면 설정 파일에 저장되고 알림이 뜨는지 본다.

## 실제 PC에서 확인하지 않은 것과 알려진 한계

W1–W14의 "문제 없음"에는 앱, Windows 버전, 키 손실의 세부가 없다. 아래는 그 보고로 해소되었는지 **기록으로는 알 수 없거나** 시험하지 않은 것이다.

- Windows 설정의 언어 화면에서 easime가 어떻게 보이는지(일본어 아래에서 보인다는 보고만 있다), 다국어 설치 창의 모양과 언어 선택(W28).
- 혼합 배율, 전체 화면 앱, 시스템 색·고대비에서의 실제 모양.
- 한국어·일본어 Windows에서의 시스템 언어 읽기(`GetUserPreferredUILanguages`는 러너에서 호출만 확인).
- 사전을 앱들이 같은 메모리 페이지로 나눠 쓰는지는 재지 않았다.
- 오른쪽 Alt 탭 뒤의 메뉴 막대, 실제 AltGr 자판, Shift+오른쪽 Alt 탭이 Windows의 Alt+Shift 단축키와 겹치는지.
- 등록한 언어(한국어)와 실제로 치는 언어(일본어)가 다르면 응용 프로그램이 입력 언어로 하는 일(맞춤법 언어, 글꼴 선택)이 어긋날 수 있다.
- ARM64 Windows의 ARM64 프로그램에는 x64·x86 DLL을 로드할 수 없을 것으로 예상한다(확인하지 않음).

## 코드 위치

| 모듈(`crates/frontend-tsf/src`) | 하는 일 | Windows API |
|---|---|---|
| `keys` | 가상 키·스캔 코드 → `KeyEvent`, 전환 키 분류 | 없음 |
| `typing` | 키 처리(`Typist`, `Step`) | 없음 |
| `profiles` | 프로필, 순환 설정, `TYPEABLE` | 없음 |
| `mode` | Windows에 알릴 입력 모드, 문서 종류, 조합을 창에 둘지 | 없음 |
| `keyboard` | 어느 Windows 키보드로 옮길지의 규칙 | 없음 |
| `marks`, `page`, `placement`, `install` | 밑줄 구간, 후보 쪽 내용, 상자 위치, DLL 옆 경로 | 없음 |
| `shared_mode` | 앱 사이 입력 언어 공유 | 공유 메모리만 있음 |
| `service` | 텍스트 서비스(COM, 키 싱크, 조합) | 있음 |
| `switcher` | 키 처리가 끝난 뒤에 키보드를 옮기게 하는 창 | 있음 |
| `registration`, `setup` | COM·프로필 등록, 사용자별 켜기 | 있음 |
| `indicator`, `candidate`, `display`, `element` | 모드 상자, 후보창, 표시 속성, UI 요소 | 있음 |
| `window`, `theme` | 창 클래스·글꼴·그리기, 시스템 색 | 있음 |
| `langbar` | 작업 표시줄의 입력 모드 단추 | 있음 |
| `diag` | 로그 | 있음 |

설정 앱은 `settings/windows`(`app`, `install`, `tr`), 설치 프로그램은 `packaging/windows`다.
