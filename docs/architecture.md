# weft 구조

## 0. 설계: 상태의 주인과 계층

weft에서 일의 순서는 **견고하고 유연한 구조 → 기능 → 견고한 에러 처리 → 성능**입니다.
기능은 이 구조 위의 정해진 자리에 붙습니다. 구조가 맞지 않으면 우회 코드를 붙이지
않습니다. 구조를 먼저 고칩니다. 이 절은 목표 구조이고, 옮기는 순서와 진행 상황은 0.7에
있습니다.

### 0.1 상태마다 주인은 하나

한 프로세스에 OS 창이 여러 개 있습니다(egui immediate viewport). 상태는 둘 중 하나에만
속합니다.

| 주인 | 타입 | 무엇 | 개수 |
|---|---|---|---|
| 앱 | `AppModel` | 설정(settings.json), 연결, 페인(세션), 문서(파일의 내용·dirty·저장), Git 데이터(저장소 상태·히스토리·refs), LSP 서버, 기록, 히스토리, 메모, 전송, 비밀번호·호스트 키, 요청 목록 | 프로세스에 하나 |
| 창 | `WindowView` | 창 자리·크기, 레이아웃(state.json의 창 몫), 탭과 분할, 포커스, 패널 보기(Files의 폴더·선택·스크롤, 검색어), 편집기 탭(어느 문서를 어떻게 보는지), Git 보기(커밋 메시지·커서·펼친 곳), LSP 보기(호버·목록), 토스트, 팔레트·메뉴·질문 창, 드래그 중인 것 | 창마다 하나 |

```
App
├─ model: AppModel          하나
├─ win: WindowView          지금 그리는 창
└─ others: Vec<WindowView>  나머지 창
```

판단 기준:
- 두 창이 같은 값을 봐야 하면 앱의 것입니다. 예: 파일의 내용, 저장소 상태, 세션.
- 창마다 달라도 되는 값은 창의 것입니다. 예: 어디를 보는지, 무엇을 고르고 입력 중인지.
- 섞인 구조체는 두지 않습니다. 데이터와 보기가 함께 있으면 둘로 나눕니다. 예:
  `GitData`/`GitView`, `Document`/`EditorTab`, `LspServers`/`LspView`.

필드를 새로 더할 때는 둘 중 어디에 둘지 위 기준으로 정합니다. 기본값은 없습니다.
`self.model.x`인지 `self.win.x`인지가 코드에 드러납니다.

### 0.1.1 섞인 구조체를 나눈 모양

**편집기.** 파일의 내용은 앱의 것이고, 탭은 창의 것입니다.

| 앱: `model.docs` (`Docs`, `DocId`로 찾음) | 창: `win.editor.tabs` (`EditorTab`) |
|---|---|
| `Document`: 호스트, 경로, 글, dirty, 디스크 시각·바뀜, 읽는 중·저장 중, 충돌, 에러, 바이트 | 보는 문서(`doc: DocId`), 갈 줄, 찾기 표시, 렌더/원문(`rich`), 읽기 모드, 이미지·PDF 보기(확대, 텍스처), diff 탭의 diff |

- 같은 파일을 두 창에서 열면 문서는 하나이고 탭이 둘입니다. 한쪽에서 고치면 다른 쪽에도
  보입니다. 저장도 한 번입니다.
- 어느 창의 탭도 보지 않는 문서는 앱에서 지워집니다(`drop_unused_docs`). 탭을 닫을 때
  저장 안 한 내용을 묻는 것은 그 문서를 보는 마지막 탭일 때뿐입니다.
- 끝낼 때 묻는 저장 안 한 파일은 앱의 모든 문서입니다. 창 하나의 것이 아닙니다.
- `scratch` 문서(메모 아닌 임시 글, diff 탭의 자리)는 그것을 만든 탭 하나의 것입니다.
  파일을 열 때 찾는 대상이 아닙니다.
- diff는 그 탭이 git에 물은 것의 답(보는 방식 포함)이라 탭의 것입니다.
- 편집기의 egui id(커서, 되돌리기)는 창 번호를 섞어 만듭니다. 두 창이 같은 문서를
  보아도 커서는 따로입니다.

**Git.** 저장소의 상태는 앱의 것이고, 무엇을 어떻게 보는지는 창의 것입니다.

| 앱: `model.git` (`GitData`) | 창: `win.git` (`GitView`) |
|---|---|
| 폴더의 작업 트리(roots, 묻는 중, 에러), 작업 트리 상태(repos), 브랜치·태그·stash 목록(`RefsData`), 커밋 뒤 이어서 할 일(then_add) | 보는 부분(변경/히스토리), 커밋 메시지·amend, 목록 커서·스크롤, 두 번 눌러야 하는 버튼, 이름 짓기 창, 히스토리(`History`), refs 보기(`RefsView`: 검색, 선택, 이름 바꾸기) |

- 히스토리 목록은 그 창의 검색·브랜치 선택에 대한 답이라 창의 것입니다. 두 창이 다른
  것을 찾으면 다른 목록을 봅니다.

**LSP.** 서버와 서버가 아는 것은 앱의 것이고, 호버와 목록은 창의 것입니다.

| 앱: `model.lsp` (`LspServers`) | 창: `win.lsp` (`LspView`) |
|---|---|
| 서버들, 열린 문서와 보낸 글, 진단(diags), 재시작 기록, 에이전트 | 호버, 포인터가 머문 곳, 읽히면 갈 곳, 참조·심볼 목록 |

**설정.** settings.json은 `Settings`(앱), state.json의 창 몫은 `WindowState`(창: 패널 배치,
레이아웃, 탭과 세션, 열린 파일)입니다.

### 0.2 계층과 의존 방향

```
weft-core   터미널 에뮬레이션, PTY, 호스트·에이전트 프로토콜(타입 있는 Op/Reply), git·lsp 파싱
   ↑        UI 없음. egui를 모름
weft-draw   키, 테마, 아이콘, 마크다운 그리기
   ↑
model       AppModel과 그 메서드: 요청 보내기, 응답 반영, 문서 저장, 세션 관리
   ↑        egui의 그리기 API를 쓰지 않음
view        WindowView + 그리기 함수: (&AppModel 읽기, &mut WindowView) → 액션
```

- 아래 계층은 위 계층을 모릅니다.
- 그리기 코드는 모델을 직접 고치지 않습니다. 액션(`Action`)을 내고, 프레임 끝에 모델
  메서드가 처리합니다. 이 메서드는 어느 창이 냈는지(`Origin`)를 받습니다.
- 에이전트 요청은 `weft_core::agent::Op`(타입)로만 만듭니다. UI 코드에 `json!({"op": ..})`가
  없습니다.

### 0.3 요청과 응답

```
view → Action → model.request(op, Origin { win, what }) → 연결
연결 → model.poll() → 응답 → Origin.what의 처리기 → 모델 갱신
                                  └─ 창에 보일 것(토스트, 목록)은 Origin.win의 창으로
```

- 모든 요청은 `Origin`을 가집니다. 응답은 요청한 곳으로 갑니다. "지금 App에 들어 있는 창"으로
  가는 일이 없습니다.
- 응답이 데이터이면 모델에 반영합니다. 그러면 그 데이터를 보는 모든 창이 다음 프레임에 그것을
  그립니다. 예: 저장소 상태를 한 번 물으면 모든 창에 보입니다.
- 요청에는 기한이 있습니다. 응답이 없거나 연결이 끊기면 실패로 끝나고 Origin에 알립니다. 영영
  기다리는 요청이 없습니다.

코드에서의 모양:

- `model.pending: HashMap<(호스트, id), Request>`, `Request { origin: Origin, what: Pending }`.
  `Origin { win }`은 요청을 만든 창의 번호입니다. 창 번호를 따로 들고 다니는 표는 없습니다.
- 응답은 `App::in_window(origin.win, ..)` 안에서 `on_reply`로 처리합니다. 그 창이 지금
  그리는 창이든, 기다리는 창이든 같습니다.
- 그 창이 닫혔으면: 데이터 응답(파일 읽기·저장, git 상태, 폴더 목록, 전송…)은 지금 창에서
  모델에 반영합니다. 그 창의 보기에만 쓰이는 응답(`Pending::for_window_only`: 검색 결과,
  프로세스 목록, 히스토리, diff, LSP 목록…)은 버립니다.
- 터미널의 이벤트(알림, cwd, 파일 열기)는 그 페인이 있는 창이 Origin입니다
  (`App::window_of_pane`). LSP 서버에 물은 것도 `Origin`을 들고 있습니다.
- 연결이 끊기면 기다리던 요청은 실패로 끝납니다(지금). 시간 기한은 에러 처리 단계에서
  요청 종류마다 정합니다.

### 0.4 에러가 가는 곳

- 에러는 그것을 일으킨 동작의 Origin 창에 보입니다. 일반 에러는 토스트, 패널 안 일이면 그
  패널 안에 표시합니다.
- 앱 전체의 일은 앱의 알림으로 가서 포커스된 창에 보입니다. 예: 연결 끊김, 설정 파일 오류.
- 모든 에러는 로그에 그대로 남습니다. 조용히 삼키는 에러가 없습니다.
- 아무것도 영원히 기다리지 않습니다. 요청마다 기한이 있습니다(`Pending::deadline`: 빠른 읽기
  30초, git log·diff 60초, 열기·저장·트리·전송 조각 120초). 기한이 지나면 요청한 창에서
  실패하고, 늦게 온 답은 로그에만 남습니다(`model.overdue`). git 명령, 검색, 파일 작업,
  LSP처럼 원래 오래 걸리는 일은 기한이 없고, 대신 멈출 수 있습니다. ssh는 keepalive로
  끊긴 연결을 45초 안에 알아챕니다.
- 외부 프로그램도 기한이 있습니다. agent의 ps는 20초, mermaid 렌더러는 60초가 지나면
  자식 프로세스까지 끝냅니다. 쓰레기 출력은 따로 읽어서 파이프가 차서 멈추는 일이 없게 합니다.
- 패닉은 그 일의 실패일 뿐입니다. 로컬 백엔드의 답(`guarded`)과 mermaid 스레드는
  catch_unwind로 감싸서 에러로 답합니다. 프로세스 전체 패닉은 로그와 `data/crashed` 표지로
  남고, 다음 시작 때 한 번 알립니다. 깨진 state.json도 같은 방식으로 다음 시작 때 알립니다.
- 성공처럼 보이는 실패는 없습니다. stat은 "없음"과 "볼 수 없음"을 구분합니다. 지우기에
  실패하면 "지웠음"이라고 하지 않습니다. 읽을 수 없는 settings.json은 "설정 없음"이
  아니라 오류로 다룹니다(그 위에 덮어쓰지 않습니다). 읽지 못한 폴더는 복사를 실패시킵니다.
- 데이터를 잃지 않습니다. 쓰기에 실패한 메모는 저장 안 된 파일처럼 닫기 전에 묻습니다.
  쓰기 도중 실패하면 디스크의 파일이 잘렸을 수 있다고 말합니다(본문은 편집기에 남아 있음).
  탭이 닫힌 뒤 도착한 저장 실패도 알립니다.
- 반복되는 실패는 한 번만 알립니다(메모 저장, settings.json 저장, serial 로그). 다시 성공한
  다음 또 실패하면 그때 다시 알립니다.

### 0.5 한 프레임

```
update()
├─ model.poll()                 PTY 출력, 응답 → 모델 (창과 무관)
├─ 창마다 (메인 창, 그 다음 다른 창들 show_viewport_immediate)
│   ├─ tick(model, win)        토스트 만료, 디스크 변경 확인, 그 창 호스트의 상태
│   ├─ draw(&model, &mut win)  → 액션
│   └─ model.apply(actions, Origin(win))
└─ 닫힌 창 정리, 저장(state.json: 메인 창 자리 + "more"에 다른 창들)
```

### 0.6 창마다 다른 egui 상태

egui의 `Memory`(임시 데이터, 팝업)는 모든 viewport가 공유합니다. 그래서 창의 임시 상태는
egui 메모리에 두지 않고 `WindowView`에 둡니다. egui id가 꼭 필요하면 `win.id("이름")`(창 번호가
섞인 id)으로만 만듭니다. 맨 `Id::new("...")`는 쓰지 않습니다. 구조 테스트가 이것을 지킵니다.

### 0.7 옮기는 순서와 구조 테스트

각 단계가 끝날 때마다 테스트와 clippy가 통과해야 합니다.

1. (완료) `AppModel` / `WindowView`로 나누기: `App { model, win, others }`. `window_fields!`와
   swap을 없앱니다.
2. (완료) 섞인 구조체 나누기: `Document`/`EditorTab`, `GitData`/`GitView`(History·RefsView 포함),
   `LspServers`/`LspView`, `Prefs`(settings.json)/`WindowState`(state.json).
3. (완료) 요청에 `Origin` 달기, 응답 처리기 나누기, 타입 있는 `agent::Op`. 창으로 보내던 우회
   코드(`pending_win`, `win_of_pane`, LSP의 창 번호)를 없앱니다.
4. (완료) `poll`을 모델 것과 창 것(`tick`)으로 나누기. 창 id 도우미를 만들고 탭 바의 임시 상태를
   `WindowView`로 옮깁니다.
5. 파일 나누기: (완료) ui_panels.rs → tabbar, status, side/*, editor_ui, palette, dialogs/*,
   commands. (완료) host.rs → conn, local_ops, profile, boot(셸·에이전트 시작 명령).
6. (완료, `src/structure.rs`) 구조 테스트(`doccheck`처럼 CI에서 깨지게):
   - weft-core에 egui가 없음
   - model 쪽 파일이 그리기 API를 쓰지 않음
   - 맨 `Id::new("...")`가 없음
   - UI 쪽 파일에 `json!({"op"`가 없음

그 다음이 창 기능(탭 옮기기 등)의 마무리, 에러 처리, 성능입니다.

## 1. UI 계층

```
창 하나 (WeftApp → App; 창마다 이 트리 하나, 0.1)
├─ 상태바                          TopBottomPanel::bottom → App::ui_status
└─ 나머지 전체 (CentralPanel)       → App::ui_layout
    레이아웃 트리  settings.layout: Layout
    ├─ Layout::Split { id, vertical, ratio, a, b }     패널끼리 나누기 (중첩)
    └─ Layout::Panel { region }                         패널 하나
        ├─ Region::Side    → ui_sidebar   Files / Commands / Search / Procs
        ├─ Region::Editor  → ui_editor    파일 탭 → 편집창 (마크다운 in-place)
        └─ Region::Terms   → ui_tabbar + ui_panes
             App::tabs: Vec<Tab>                  탭
              └─ Tab::root: Node                  탭의 분할 트리
                  ├─ Node::Split { vertical, ratio, a, b }
                  └─ Node::Leaf(pane_id)          페인
                      └─ App::panes[pane_id]: Pane
                          ├─ term: Term   VT 격자, 스크롤백, 명령 블록 (term.rs)
                          ├─ pty: Pty     셸 프로세스 (pty.rs)
                          └─ widgets      인라인 위젯 (widgets.rs)
떠 있는 레이어 (마지막에 그려서 위에 덮임)
    팔레트, 연결 창, 비밀번호 창, 테마 메뉴, 토스트, 패널 드래그 표시 (ui_dock_drop)
```

용어:

| 용어 | 뜻 | 코드 |
|---|---|---|
| 패널 | 레이아웃 트리의 잎. 끌어서 옮길 수 있는 큰 구역 | `Region`, `Layout::Panel` |
| 탭 | 터미널 패널 안의 작업 화면 하나. 탭마다 자기 분할 트리 | `Tab` |
| 분할 | 둘로 나누기. 패널 층(`Layout`)과 페인 층(`Node`) 두 곳에 있음 | `Layout::Split`, `Node::Split` |
| 페인 | 터미널 하나 | `Pane` |

egui의 `Panel`/`Window`와 헷갈리지 않게: egui `SidePanel` 등은 상태바에만 쓰고, weft의 "패널"은
CentralPanel 안을 `Layout` 트리로 직접 나눈 사각형입니다. egui `Window`/`Area`는 떠 있는 창(팔레트 등)입니다.

## 2. 한 프레임

상태는 `AppModel`(앱)과 `WindowView`(창)에 있고(0.1), `update()`가 매 프레임 그 상태로 화면 전체를 다시 만듭니다 (immediate mode). 목표 순서는 0.5입니다. 아래는 창 하나 안의 그리기 순서입니다.

```
update()                                   main.rs
├─ 테마·배율 적용
├─ poll()            PTY 출력 → Term, 에이전트 응답 처리
├─ handle_global_keys
├─ 상태바
├─ ui_layout         Layout 트리 → 패널 사각형 → 패널마다 그리기, 경계선 드래그
├─ 떠 있는 것들 (팔레트, 연결, 토스트, 드래그 표시 …)
└─ apply_actions()   그리는 중에 쌓인 Action 처리 (분할, 연결, 파일 열기 …)
```

입력은 `App`을 고치고, 화면은 다음 프레임에 바뀐 `App`대로 그려집니다. 패널을 옮기는 것도
`settings.layout`을 바꾸는 것뿐입니다(`Layout::moved`).

## 3. 활성 터미널을 따라 바뀌는 것

패널은 하나씩이지만, 일부 내용은 "지금 활성인 페인"(활성 탭의 `Tab::active`)을 기준으로 보여 줍니다.

| 패널 | 기준 |
|---|---|
| Files | follow가 켜져 있으면 활성 페인의 cwd (OSC 7), 원격이면 원격 파일 |
| Commands | 활성 페인의 명령 블록 |
| Procs, Search | 활성 페인의 호스트 |
| 상태바 | 호스트, cwd, 칸 수 |
| 에디터 | 무관 (열린 파일 목록은 하나) |

## 4. 터미널 페인 그리기

- 칸 크기가 고정이라 위치는 (줄, 열)에서 바로 계산됩니다. 격자 글자, 커서, 선택은 `painter`로 직접 그립니다(ui_term.rs).
- ASCII는 런 단위, 그 외 문자는 칸 단위로 그려 폴백 폰트가 열을 밀지 않습니다.
- **명령 블록**: OSC 133으로 경계를 추적(term.rs `Block`) → 거터 막대, 상태 배지, hover 툴바를 격자 위에 겹쳐 그림.
- **인라인 위젯**: 원격 헬퍼가 OSC 7777로 위젯을 보내며 같은 줄 수의 텍스트 폴백을 출력 → GUI가 그 줄들 위에 덮어 그림.
- 크기가 바뀌면 열×행을 다시 계산해 리플로우(term.rs `reflow`)하고 PTY에 알림. 끄는 중에는 120ms 디바운스.
- 한글 IME: 조합 중에는 키를 IME에 맡기고 commit만 보냄, IME 창 위치는 커서 칸으로 계속 알림(`typed_bytes`).

## 5. 로컬 / 원격

```
로컬 페인:  pwsh / Windows PowerShell / cmd / nushell (+ 셸 통합)  ── ConPTY ── Pty
원격 페인:  ssh -tt host '<부트스트랩>'  → 로그인 셸($SHELL) + 그 셸의 통합 (메모리로만)
원격 에이전트: ssh -T host '<부트스트랩>' → python3 -c "exec(stdin)" (agent.py를 stdin으로)
```

- 원격에는 아무것도 저장하지 않습니다(rc는 프로세스 치환, 에이전트는 stdin).
- 원격에서 쓰는 건 ssh + POSIX 도구 + python 표준 라이브러리뿐. 렌더링·검색 필터·정렬·히스토리는 전부 로컬.
- 비밀번호는 입력했을 때만 SSH_ASKPASS(weft.exe 자신)로 넘기고, 아니면 키/ssh-agent.
- 셸별 통합, 통합이 없는 셸의 추정, OSC 목록, python이 필요한 곳: [shell-integration.md](shell-integration.md).

## 6. immediate mode에서 레이아웃을 푼 방법

egui는 UI를 만드는 코드 안에서 클릭을 바로 확인하므로(`if ui.button().clicked()`), 위젯을 만드는 순간
위치가 정해져 있어야 합니다. 여러 위젯을 함께 봐야 정해지는 배치는 이렇게 풉니다.

| 경우 | 방법 | 예 |
|---|---|---|
| 칸 크기가 고정 | 좌표를 바로 계산해 직접 그림 | 터미널 격자, 블록 막대 |
| 바깥 크기를 먼저 앎 | 트리로 사각형을 나눠 준 뒤 그 안에서 그림 | `Layout`, `Node` 분할 |
| 내용을 다 그려야 크기를 앎 | 빈 도형으로 자리 예약 → 나중에 채움 (`Shape::Noop` → `painter.set`) | 마크다운 코드 블록 배경 |
| 형제들 크기를 다 알아야 함 | 미리 한 번 재고 그 값으로 배치 | 마크다운 표 열 폭 (`sections_width`) |
| 다른 패널 위치가 필요 | 그 프레임에 그려진 사각형을 기록해 둠 | 드래그 놓을 곳 (`panel_rects`) |
