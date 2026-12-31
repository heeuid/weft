//! Help window text: keys and mouse beyond the command list, and what each
//! feature does, in Korean and in English (the system's language picks one
//! at first; the window switches). Kept short; README.md has the long form.

/// Whether help is shown in Korean: as set in the window ("ko", "en"),
/// else by the system's language.
pub fn korean(setting: &str) -> bool {
    match setting {
        "ko" => true,
        "en" => false,
        _ => system_korean(),
    }
}

/// The system's language is Korean (Windows', macOS' settings; LANG and
/// the like on Linux), asked once.
fn system_korean() -> bool {
    static KO: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *KO.get_or_init(|| sys_locale::get_locale().is_some_and(|l| l.to_lowercase().starts_with("ko")))
}

/// Keys and mouse actions that are not commands (those are listed, with the
/// keys bound to them, from ui_panels::COMMANDS).
pub fn keys(ko: bool) -> &'static [(&'static str, &'static str)] {
    if ko { KEYS_KO } else { KEYS_EN }
}

/// (title, text) for the Features tab.
pub fn features(ko: bool) -> &'static [(&'static str, &'static str)] {
    if ko { FEATURES_KO } else { FEATURES_EN }
}

const KEYS_KO: &[(&str, &str)] = &[
    ("Ctrl+C", "선택한 글자 복사 (선택이 없으면 ^C로 중단)"),
    ("Ctrl+V", "붙여넣기 (bracketed paste). vim·nano 같은 전체 화면 프로그램 안에서는 그 프로그램의 키(^V)로 가고, 붙여넣기는 Ctrl+Shift+V나 Shift+Insert. 누가 받을지는 Keyboard shortcuts…에서 키 옆의 weft·program·auto. Mac은 ⌘V가 붙여넣기, Ctrl+V는 프로그램에"),
    ("Ctrl+S", "에디터: 파일 저장"),
    ("Ctrl+F / Ctrl+H", "에디터: 찾기 / 바꾸기 (text·fuzzy·glob·regex, 바꾸기는 text·regex, Aa 대소문자, Enter·F3 다음, Shift+Enter·Shift+F3 이전, Replace 하나 / All 전부, Esc 닫기)"),
    ("Ctrl+클릭", "경로(src/main.rs:12 포함)는 에디터로, URL은 브라우저로"),
    ("드래그", "글자 단위로 선택"),
    ("더블클릭 (+드래그)", "단어 단위로 선택"),
    ("세 번 클릭 (+드래그)", "줄 단위로 선택"),
    ("복사 모드 (Ctrl+Shift+X)", "키보드로 선택: hjkl·w b e·0 ^ $·gg G·H M L·Ctrl+u/d/b/f로 이동, v 글자·V 줄·Ctrl+v 사각형, o 반대쪽 끝, y/Enter 복사, Esc/q 나가기"),
    ("Alt+드래그", "사각형(열) 선택: 각 줄의 같은 칸들, 복사하면 줄마다 한 줄"),
    ("Shift+드래그, Shift+우클릭", "마우스를 쓰는 앱(nvim, htop…) 안에서 weft 선택 / weft 메뉴"),
    ("Ctrl+휠", "글자 크기"),
    ("Ctrl+Shift+휠", "화면 배율 (아이콘·탭·패널까지)"),
    ("탭 가운데 클릭", "탭 닫기 (우클릭: 다른 탭·오른쪽·왼쪽·모두 닫기)"),
    ("패널 손잡이 ⋮⋮ 끌기", "패널을 다른 패널 옆이나 창 가장자리로 옮기기"),
];

const KEYS_EN: &[(&str, &str)] = &[
    ("Ctrl+C", "copy the selected text (with nothing selected, ^C: interrupt)"),
    ("Ctrl+V", "paste (bracketed paste). In a full-screen program (vim, nano) it is that program's key (^V); paste there with Ctrl+Shift+V or Shift+Insert. Who gets it: the word by the key in Keyboard shortcuts… (weft, program, auto). On a Mac ⌘V pastes and Ctrl+V is the program's"),
    ("Ctrl+S", "editor: save the file"),
    ("Ctrl+F / Ctrl+H", "editor: find / replace (text·fuzzy·glob·regex, replace in text·regex, Aa for case, Enter·F3 next, Shift+Enter·Shift+F3 previous, Replace one / All, Esc closes)"),
    ("Ctrl+click", "a path (src/main.rs:12 too) opens in the editor, a URL in the browser"),
    ("drag", "select by characters"),
    ("double-click (+drag)", "select by words"),
    ("triple-click (+drag)", "select by lines"),
    ("copy mode (Ctrl+Shift+X)", "select with the keyboard: move with hjkl·w b e·0 ^ $·gg G·H M L·Ctrl+u/d/b/f, v characters·V lines·Ctrl+v block, o the other end, y/Enter copies, Esc/q leaves"),
    ("Alt+drag", "block (column) selection: the same cells of each line, copied as a line each"),
    ("Shift+drag, Shift+right-click", "weft's selection / weft's menu inside an app that uses the mouse (nvim, htop…)"),
    ("Ctrl+wheel", "text size"),
    ("Ctrl+Shift+wheel", "zoom (icons, tabs and panels too)"),
    ("middle-click a tab", "close it (right-click: close the others, to the right, to the left, all)"),
    ("drag a panel's ⋮⋮ handle", "move the panel beside another or to the window's edge"),
];

const FEATURES_KO: &[(&str, &str)] = &[
    (
        "명령 블록",
        "셸이 명령의 시작과 끝을 알려 주면(OSC 133) 명령마다 블록이 됩니다. 왼쪽 막대 색이 상태(실행 중 / 성공 / 실패), \
         오른쪽 배지가 종료 코드와 걸린 시간입니다. 블록에 마우스를 올리면 명령 복사, 출력 복사, 다시 실행, 컴포저로 편집, \
         접기, 에디터로 열기 버튼이 나옵니다. 알려 주지 않는 셸은 출력이 멈춘 것을 보고 블록을 추정합니다(종료 코드 없음).",
    ),
    (
        "컴포저 (Ctrl+Space, Mac은 ⌘⇧.)",
        "프롬프트 자리에 뜨는 여러 줄 입력창. Tab = 경로 완성, ↑↓ = 앞부분이 같은 히스토리, → = 제안 받기, \
         Enter = 실행, Shift+Enter = 줄바꿈, Esc = 닫기.",
    ),
    (
        "찾기: 스크롤백, History, 파일, grep",
        "Ctrl+Shift+F = 지금 페인의 스크롤백에서 찾기(선택한 글자로 시작, 치는 동안 가장 최근 것을 보여 주고 Enter = 위로, Shift+Enter = 아래로). History 탭(Ctrl+Shift+H, ↑↓로 고르고 Enter로 열기) = 모든 호스트·날짜의 명령 기록에서 \
         명령(text / fuzzy / glob / regex)과 출력을 찾기. Files 탭의 필터 = 루트 아래 파일 이름. /home/me/src/, ~/x, ./x, ../x 처럼 경로를 치면 전체 경로로 맞춰 치는 동안 그 아래가 좁혀지고, 루트 밖 경로는 Enter로 그 폴더로 가거나 파일을 엶. 경로는 모드의 규칙으로 먼저 읽음: regex에서 \\.\\./ 는 ../, 폴더 뒤의 패턴은 그 폴더 안의 이름과 맞춤(../run/qid-(1|2)-). Search 탭 = 파일 내용(grep): 치는 동안 찾고(Enter 필요 없음), 모드·대소문자를 바꾸면 다시 찾음. glob은 줄 어디서든(TODO*fix). \
         목록의 검색칸(도움말, 단축키, 메모, 탭, 글꼴, 브랜치)은 열면 바로 칠 수 있고 ↑↓로 고르고 Enter로 고름; 낱말은 순서 상관없이 모두 있는 것.",
    ),
    (
        "사이드 패널 (Ctrl+Shift+B)",
        "Files: 터미널이 있는 폴더를 따라가는 트리. 더블클릭 = 파일 열기 / 폴더로 cd, ↵ 버튼 = 보고 있는 폴더로 cd. \
         Commands: 지금 페인의 명령 목록. History: 저장된 명령 기록. Search: 내용 검색. Procs: 프로세스 표(정렬, TERM/KILL; 원격과 이 PC 모두). \
         Outline: 에디터 파일의 심볼(클래스, 함수…) 트리(언어 서버).",
    ),
    (
        "Git (사이드 패널 Git 탭)",
        "Files가 보는 폴더의 저장소를 이 PC와 원격 모두에서 보여 줍니다. Files 행의 글자: M 수정, A 추가, D 삭제, R 이름 바꿈, ? 추적 안 함, \
         U 충돌, 폴더의 • = 안에 변경 있음. Files 위 줄 = 브랜치, ↑↓ 앞섬·뒤처짐, 변경 개수(누르면 Git 탭). Git 탭: 파일 클릭 = 변경 내용, \
         + 스테이지, − 해제, ↶ 되돌리기(5초 안에 한 번 더), 메시지를 쓰고 Commit(Ctrl+Enter), Amend = 마지막 커밋 고치기(그 메시지가 채워짐). 목록을 클릭한 뒤 ↑↓ = 옮기며 보기, Enter = 열기, \
         Space = 스테이지/해제. diff 탭: Inline / Side by side, 바뀐 줄을 한 줄로, F7 / Shift+F7 = 다음 / 이전 변경, @@ 줄의 버튼 = 그 hunk 스테이지·해제·되돌리기, \
         줄 클릭(Shift+클릭 = 범위) = 고른 줄만. Blame(Files나 에디터 탭 우클릭): 줄마다 마지막으로 바꾼 커밋, 왼쪽 클릭 = 그 커밋의 변경. \
         충돌: Git 탭의 ours / theirs = 그쪽 파일로 해결, 에디터의 충돌 막대 = 블록마다 ours / theirs / both. Log: 커밋 그래프, \
         메시지·작성자·경로·내용·해시로 찾기(치는 동안 찾음, 해시는 Enter; 메시지 낱말은 순서 상관없이), Branches: 메뉴 = 보여 줄 브랜치(체크아웃한 것, 전부, 고른 것), 우클릭 = 비교·브랜치·태그·체크아웃·cherry-pick·revert·reset. \
         Branches(구역): 브랜치·원격 브랜치·태그·stash, 더블클릭 = 체크아웃, 우클릭 = 체크아웃·새 브랜치·이름 바꾸기·삭제·Log에서 보기·비교, \
         Stash changes(메시지 선택), stash 우클릭 = Apply·Pop·Drop. Ctrl+Shift+G = Git 탭. \
         fetch·pull·push는 그 호스트의 터미널에서 실행합니다.",
    ),
    (
        "파일 만들기, 이름 바꾸기, 지우기",
        "Files의 행을 우클릭: New folder / New file(폴더에서는 그 안에, 파일에서는 그 옆에), Rename, Delete. 머리의 + = 보고 있는 폴더에 만들기. \
         로컬과 원격 모두 되고, 같은 이름이 있으면 덮어쓰지 않습니다. 지우기는 먼저 묻고, 휴지통으로 보낼지 완전히 지울지 고릅니다 \
         (이 PC, 원격 Linux·macOS: 파일 관리자에서 되살릴 수 있는 그 시스템의 휴지통). 원격 Windows는 휴지통 없이, 되돌릴 수 없다고 알린 뒤 지웁니다.",
    ),
    (
        "닫기 전에 묻기, 다시 열기, 버전",
        "저장 안 한 파일이 있는 탭을 닫거나 명령이 아직 도는 터미널을 닫을 때(창 닫기·재시작 포함) 먼저 묻습니다. 묻는 창의 체크 상자나 \
         팔레트 'Ask before…'로 끄고 켭니다. 닫을 때 열려 있던 터미널, 에디터 파일(Rich/Source, Read), 펼친 폴더는 다음에 그대로 열립니다. \
         버전은 이 창 위쪽, 팔레트 'About weft', 명령줄 weft --version 으로 봅니다. 그 옆의 Display test = 블록 문자·색·열 정렬·상자 선을 \
         지금 폰트로 그린 시험 화면(무엇을 봐야 하는지 적혀 있음).",
    ),
    (
        "설정",
        "팔레트(Ctrl+Shift+P)나 ☰ 메뉴의 Settings…: General에서 테마·글꼴·글자 크기·커서·셸·숨김 파일 같은 설정을 바꾸면 바로 적용되고 \
         저장됩니다. Hosts에는 weft가 기억하는 호스트(접속한 ssh, 연 시리얼 콘솔)가 있고 Forget을 두 번 누르면 지웁니다. Advanced는 \
         settings.json을 직접 고치는 곳입니다(Apply로 적용, 틀린 곳은 줄·칸으로 알려 줌). settings.json을 다른 에디터로 고쳐 저장하면 \
         1초 안에 적용되고, JSON이 틀린 동안에는 weft가 그 파일에 아무것도 쓰지 않습니다. 열린 탭 같은 weft의 기억은 state.json에 따로 있습니다. \
         weft를 여러 개 띄우면 각자 창이고, 다른 weft가 떠 있을 때 닫은 창은 잊고 마지막 창은 다음에 열립니다. 한꺼번에 꺼지면(컴퓨터 끄기) \
         모두 다시 열립니다(General > Windows에서 마지막 하나 / 안 함으로 바꿀 수 있음).",
    ),
    (
        "파일 전송 (로컬 ↔ 원격, 원격 ↔ 원격)",
        "Files의 파일·폴더를 끌어 다른 사이드 패널의 Files, 폴더, 터미널(그 셸의 폴더) 위에 놓으면 복사합니다. 우클릭 Download = \
         이 PC의 다운로드 폴더(시스템이 정한 곳)로, Send to = 다른 패널·터미널의 폴더로. 탐색기에서 끌어 놓아도 됩니다. 사이드 패널을 나눠 머리의 호스트 이름(▾)에서 \
         다른 호스트를 고르면 양쪽 창이 됩니다. weft가 512 KB씩 중계하고, 받는 쪽엔 .weft-part로 쓰다 끝나면 이름을 바꿉니다. 같은 이름이 \
         있으면 '이름 (1)'. 오른쪽 아래 목록에서 진행률과 취소. 여러 개: Ctrl+클릭으로 더하고 빼기, Shift+클릭으로 범위, 행들 아래 빈 곳에서 \
         상자 끌기, Ctrl+A 전부, Esc 해제; 하나를 끌면 고른 것 모두. 창 밖으로 끌면 다른 앱(브라우저 업로드, 파일 관리자)에 놓을 수 있습니다; \
         원격 파일은 이 PC로 먼저 받아 옵니다. Wayland 창에서는 아직 안 됩니다.",
    ),
    (
        "에디터 (Ctrl+Shift+J)",
        "로컬·원격 파일을 탭으로 엽니다. 원격 파일은 에이전트가 읽고 저장할 때만 쓰며, 그사이 바뀌었으면 알려 줍니다. \
         구문 강조(약 200개 언어), 이미지(SVG 포함)와 PDF 보기. SVG는 Picture / Source로 그림과 원문을 오갑니다. 마크다운은 편집창이 곧 렌더링된 문서이고(Rich / Source), \
         ```mermaid 블록은 그림으로 보입니다.",
    ),
    (
        "언어 서버 (LSP)",
        "clangd, rust-analyzer, pyright 같은 언어 서버가 설치되어 있으면 파일을 열 때 저절로 켜집니다(원격 파일은 그 호스트의 것). \
         정의로 이동 F12 또는 Ctrl+클릭, 참조 찾기 Shift+F12(Search 탭에), 뒤로 Ctrl+Alt+- 와 앞으로 Ctrl+Shift+-(마우스 뒤로·앞으로 버튼도), \
         다음·이전 문제 F8·Shift+F8, 단어 위에 마우스를 잠시 두면 설명(그 창으로 마우스를 옮기면 남아 있어 스크롤·선택·복사, 오른쪽·아래 가장자리나 모서리를 끌어 크기 조절(기억됨, 모서리 더블클릭은 원래대로), 위쪽 띠를 끌어 옮기면 그 자리에 남고 그동안 다른 단어 설명은 뜨지 않음(바깥을 클릭하거나 다른 파일로 가면 닫힘), Esc로 닫기). 같은 것을 본문 우클릭 메뉴와 툴바의 서버 이름(● clangd) 메뉴에서도 고릅니다. \
         사이드 패널의 Outline 탭(팔레트 \"Outline\")은 파일의 심볼 트리: 누르면 그곳으로(뒤로로 돌아옴), 화살표로 접기, 이름으로 필터(↑↓로 고르고 Enter로 이동, Esc로 지움), 커서가 있는 심볼 표시, 고치면 따라 바뀜. \
         자동 완성은 하지 않습니다. 서버가 없으면 그 자리에 설치 방법이 나옵니다. 어떤 서버를 쓸지, 끄기는 Settings > Language servers. \
         C/C++는 프로젝트에 compile_commands.json이나 compile_flags.txt가 있어야 헤더까지 압니다.",
    ),
    (
        "메모 (Ctrl+Shift+M)",
        "에디터 탭 줄의 + 로 새 메모, 그 옆 탭 목록(N tabs ▾, 또는 팔레트 Open memo…)으로 찾아 열기·삭제. 목록은 열린 탭을 종류별(Files, Git, Tools)로, 그 아래 모든 메모를 보여 주고 한 칸으로 함께 찾습니다. data/memos 아래 마크다운 파일이고 따로 저장할 필요 없이 바로 저장됩니다. \
         탭 이름은 첫 줄, 빈 채로 닫으면 지워집니다.",
    ),
    (
        "원격 호스트 (Ctrl+Shift+N)",
        "user@host 또는 ~/.ssh/config의 Host. 터미널은 ssh 그대로이고, 파일 패널·에디터·grep·프로세스 표는 ssh 너머 \
         python 에이전트가 처리합니다. 원격 디스크에는 아무것도 남기지 않습니다(셸 통합과 에이전트는 메모리에서만 실행). \
         키 인증과 ssh-agent를 권장합니다: 그러면 weft가 비밀번호를 가질 일이 없습니다. 처음 보는 호스트의 키는 weft 창에서 \
         지문을 보여 주고 믿을지 묻습니다.",
    ),
    (
        "원격 헬퍼",
        "wls [DIR] = 정렬되는 파일 표, CMD | wtable = 표로 보기, wchoose a b c = 선택 목록, wprogress = 진행 막대, \
         wopen FILE [LINE] = 로컬 에디터로 열기, wnotify MSG = 알림, wclip = 이 컴퓨터 클립보드로 복사.",
    ),
    (
        "마우스를 쓰는 앱",
        "nvim(mouse=a), vim, htop, tmux처럼 마우스를 요청한 앱에서는 드래그·우클릭이 앱으로 갑니다. \
         Shift를 누르면 weft 선택 / weft 메뉴입니다. 다른 곳에서는 Shift가 있든 없든 weft 것입니다. \
         ssh 너머 Neovim 0.10+에서 \"+y 하면 이 컴퓨터 클립보드로 복사됩니다(OSC 52). \
         \"+p처럼 원격 프로그램이 클립보드를 읽으려 하면 매번 묻습니다(Enter 주기, Esc 안 주기).",
    ),
    (
        "레이아웃과 모양",
        "패널 손잡이(⋮⋮)를 끌어 어디로든 옮기고, 경계선을 끌어 크기를 바꿉니다. 사이드 패널과 에디터는 손잡이 옆 \
         분할 버튼으로 여러 개로 나눕니다(클릭 = 아래, 우클릭 = 오른쪽; 사이드 패널은 각자 다른 탭, 에디터는 각자 다른 파일). \
         그 옆 —는 그 패널을 상태바로 최소화(누르면 제자리로), ✕는 닫기: 여럿 중 하나면 그 패널만, 마지막 하나면 숨김(에디터 파일은 열린 채, Ctrl+Shift+B / Ctrl+Shift+J로 다시). \
         터미널도 탭바의 —(또는 상태바의 터미널 버튼)로 최소화: 상태바에 지금 세션이 보이고 ▴로 세션을 고르며(최소화된 채), 이름을 누르면 다시 나옴. \
         에디터 탭이나 사이드 패널의 보기를 탭 줄 밖으로 끌어 패널 위에 놓으면 그 자리에 새 에디터(사이드 패널)로 열림. 페인은 하나여도 제목 줄이 있음. \
         터미널 페인은 헤더를 끌어 같은 탭의 다른 페인 가장자리(그쪽으로 분할)나 가운데(자리 바꾸기)에 놓습니다. \
         탭 이동: Alt+1…8 / Alt+9(마지막; Mac은 ⌘1…9), Ctrl+Tab / Ctrl+Shift+Tab, 탭 닫기 Ctrl+F4(Mac은 ⌘W): 키보드가 있는 패널(터미널, 에디터, 사이드; 사이드의 보기는 닫히지 않음)의 탭에. 탭 줄 끝의 개수(3 tabs ▾, Ctrl+Shift+A)는 모든 탭 목록(전체 이름으로 찾아 전환·닫기). 탭 이름: 탭 더블클릭이나 우클릭 Rename tab…(비우면 호스트 · 폴더로). 분할된 페인 크기: Alt+Shift+←↑→↓. 상태바 왼쪽 끝은 창의 버튼: ☰ 모든 명령, 터미널, 사이드 패널, 에디터, 팔레트, ?, Aa = 터미널 폰트와 아이콘 폰트 \
         (내장 Nerd Font, data/fonts, 설치된 폰트), 해/달 = 테마. 상태바 오른쪽 끝의 종 = 지나간 알림 목록. 상태바의 A− A+ = 글자 크기, − % + = 화면 배율. 도움말·설정·단축키·시리얼 로그 팝업 제목 줄의 에디터 버튼 = 에디터 탭으로 열기(탭의 버튼으로 다시 팝업, 탭 ✕ = 닫기). \
         폰트에 없는 글자(다른 나라 문자 등)는 이 컴퓨터에 설치된 폰트에서 찾아 보여 줍니다.",
    ),
    (
        "기록과 비밀번호 (Privacy…)",
        "끝난 명령과 출력, 명령 히스토리, weft 로그, 에이전트 로그를 항목마다 켜고 끄고, 보관 기간과 최대 크기를 정합니다. \
         키 입력은 어디에도 쓰지 않고, 앞에 공백을 붙인 명령은 기록에서 빠집니다. ssh 비밀번호는 디스크에 쓰지 않고 \
         메모리에서 암호화해 두며(키는 주기적으로 교체), ssh에는 한 번 쓰고 사라지는 표로 넘깁니다.",
    ),
    (
        "셸",
        "서버에 tmux 3.0 이상이 있으면 원격 터미널은 weft를 꺼도, 연결이 끊겨도 계속 돕니다(호스트마다 팔레트 Shells…의 체크로 끌 수 있음). \
         다시 켜거나 연결되면 같은 셸이 그동안 한 일과 함께 그대로 돌아옵니다. tmux 화면이나 키는 보이지 않습니다. 탭을 닫으면 그 셸은 끝나고, 남아 있는 셸은 Shells…에 나옵니다. weft를 닫으면서 모두 끝내려면 팔레트의 Close weft and end its remote terminals를 씁니다. \
         로컬 셸은 Windows에서 PowerShell 7 / Windows PowerShell / cmd / nushell, macOS·Linux에서 로그인 셸이나 고른 셸입니다(팔레트 Shells…). \
         bash, zsh, fish, PowerShell은 셸 통합으로 명령 블록과 현재 폴더를 정확히 알고, 편집 모드(vi·emacs)와 상관없이 weft의 실행이 줄을 비웁니다. \
         그 밖의 셸은 추정합니다.",
    ),
];

const FEATURES_EN: &[(&str, &str)] = &[
    (
        "Command blocks",
        "Where the shell says where each command starts and ends (OSC 133), each command is a block. The bar on the left is its state \
         (running / succeeded / failed), the badge on the right its exit code and how long it took. Over a block: copy the command, copy its \
         output, run it again, edit it in the composer, fold it, open it in the editor. A shell that says nothing gets blocks guessed from where \
         its output stops (no exit code).",
    ),
    (
        "Composer (Ctrl+Space, ⌘⇧. on a Mac)",
        "A many-line input where the prompt is. Tab = complete a path, ↑↓ = history starting the same, → = take the suggestion, \
         Enter = run, Shift+Enter = a new line, Esc = close.",
    ),
    (
        "Finding: scrollback, History, files, grep",
        "Ctrl+Shift+F = find in this pane's scrollback (starting from the text selected; the newest hit shown as you type, Enter = up, Shift+Enter = down). The History tab (Ctrl+Shift+H; Up/Down to choose, Enter to open) = find commands (text / fuzzy / glob / regex) and their output \
         in the record of every host and day. The Files tab's filter = file names under its root; a path typed there (/home/me/src/, ~/x, ./x, ../x) is matched with full paths, narrowing as it is typed, and one outside the root is gone to or opened with Enter. The path is read with the mode's rules first (\\.\\./ is ../ in regex), a pattern after its folders matched with the names in the folder they name (../run/qid-(1|2)-). The Search tab = file contents (grep): searched as you type (no Enter needed), again when the mode or case changes; a glob is found anywhere in a line (TODO*fix). \
         A list's search (Help, Keyboard shortcuts, Memos, tabs, Fonts, branches) takes typing as it opens; Up/Down to choose, Enter to take; the words typed are found in any order.",
    ),
    (
        "Side panel (Ctrl+Shift+B)",
        "Files: a tree that follows the terminal's folder. Double-click = open a file / cd to a folder, the ↵ button = cd to the folder shown. \
         Commands: this pane's commands. History: the commands kept. Search: contents. Procs: a table of processes (sorted, TERM/KILL; remote \
         and on this PC). Outline: the editor's file's symbols (classes, functions…) as a tree (language server).",
    ),
    (
        "Git (the side panel's Git tab)",
        "The work tree of the folder Files shows, on this PC and remote hosts. Letters on Files' rows: M modified, A added, D deleted, \
         R renamed, ? untracked, U in conflict; a folder's • = changes in it. The line above Files = the branch, ↑↓ ahead and behind, how many \
         changes (a click: the Git tab). The Git tab: click a file = its changes, + stage, − unstage, ↶ discard (again within 5 s), write a \
         message and Commit (Ctrl+Enter), Amend = change the last commit (its message filled in). Click in a list, then ↑↓ = move and show, Enter = open, Space = stage / unstage. The diff tab: \
         Inline / Side by side, a changed line as one, F7 / Shift+F7 = the next / previous change, the @@ row's buttons = stage, unstage \
         or discard that hunk, click a line (Shift+click: a run) = those lines alone. Blame (right-click a file in Files or its editor tab): \
         each line's last commit, a click on its left = that commit's change. Conflicts: the Git tab's ours / theirs = that side's \
         file, resolved; the editor's conflict bar = each block as ours, theirs or both. The Log: the commit graph, found by \
         message, author, path, content or hash (as you type, a hash on Enter; a message's words in any order); the Branches: menu = whose commits (the one checked out, all, those ticked); right-click = \
         compare, branch, tag, check out, cherry-pick, revert, reset. Branches (the section): branches, remote branches, tags, stashes; \
         double-click = check out, right-click = check out, new branch, rename, delete, show in the Log, compare; Stash changes (with a \
         message or none), a stash's right-click = Apply, Pop, Drop. Ctrl+Shift+G = \
         the Git tab. fetch, pull and push run in a terminal of that host.",
    ),
    (
        "Making, renaming and deleting files",
        "Right-click a row in Files: New folder / New file (inside a folder, beside a file), Rename, Delete. The + at the top makes one in the \
         folder shown. Local and remote alike; a name taken is never overwritten. Delete asks first: to the trash or for good (this PC, and \
         remote Linux and macOS: that system's own trash, which its file manager puts back from). On a remote Windows there is no trash: it \
         says it cannot be undone, then deletes.",
    ),
    (
        "Asking before closing, opening again, the version",
        "Closing a tab with a file not saved, or a terminal with a command still running (the window or a restart too), asks first; the box in \
         that question or the palette's 'Ask before…' turns it off and on. The terminals, editor files (Rich/Source, Read) and open folders there \
         at closing are there again next time. The version is at the top of this window, in the palette's 'About weft' and from weft --version. \
         Beside it, Display test = test screens of block characters, colours, column alignment and box lines in the font in use (with what to \
         look for).",
    ),
    (
        "Settings",
        "Settings… in the palette (Ctrl+Shift+P) or the ☰ menu: in General, a theme, font, text size, cursor, shell, hidden files and the like \
         are applied and saved as they are changed. Hosts lists the hosts weft keeps (ssh hosts connected to, serial consoles opened); Forget \
         pressed twice takes one off. Advanced is settings.json to edit by hand (Apply uses it, and says the line and column where it is not \
         valid). settings.json saved in another editor is applied within a second; while it is not valid JSON weft writes nothing to it. What \
         weft keeps on its own (the tabs open) is in state.json. weft run more than once is a window each; one closed while another runs \
         is forgotten and the last one opens again next time; ended at once (the system shut down), they all open again (or the last one, \
         or none: General > Windows).",
    ),
    (
        "Copying files (local ↔ remote, remote ↔ remote)",
        "Drag a file or folder in Files onto another side panel's Files, a folder or a terminal (its shell's folder) to copy it there. Right-click \
         Download = to this PC's downloads folder (where the system keeps it), Send to = another panel's or terminal's folder. Dragging in from \
         the file manager works too. Split the side panel and pick another host at its top (▾) for two sides. weft carries it 512 KB at a time, \
         written as .weft-part and renamed when whole; a name taken becomes 'name (1)'. Progress and cancel at the bottom right. Several: \
         Ctrl+click adds or takes one, Shift+click a range, a box dragged in the space below the rows, Ctrl+A all, Esc none; dragging one \
         drags them all. Dragged out of the window they go to another app (a browser's upload, a file manager); a remote host's are \
         fetched to this PC first. Not yet from a Wayland window.",
    ),
    (
        "Editor (Ctrl+Shift+J)",
        "Local and remote files in tabs. A remote file is read by the agent and written only when saved; changed there meanwhile, it says so. \
         Syntax colours (about 200 languages), images (SVG too) and PDFs shown; an SVG turns to its source and back (Picture / Source). Markdown is edited as the rendered document (Rich / Source), and \
         ```mermaid blocks show as diagrams.",
    ),
    (
        "Language servers (LSP)",
        "A language server installed (clangd, rust-analyzer, pyright…) starts by itself when a file of its language opens (a remote file's on its host). \
         Go to definition F12 or Ctrl+click, find references Shift+F12 (in the Search tab), go back Ctrl+Alt+- and forward Ctrl+Shift+- (the mouse's back and forward buttons too), \
         next / previous problem F8 / Shift+F8, and what it says of a word when the pointer rests on it (move the pointer onto that box and it stays, to scroll, select and copy; drag its right or bottom edge or its corner to size it, kept, a double click on the corner sets it back; drag its top to move it, and it stays there, no other word's shown meanwhile, till a click off it or another file; Esc closes it). The same from a right click on the text and from the server's name on the toolbar (● clangd). \
         The side panel's Outline tab (the palette's \"Outline\") is the file's symbols as a tree: a click goes to one (Go back comes back), its arrow folds it, the filter finds one by name (Up and Down choose, Enter goes, Esc clears it), the one the cursor is in is marked, and it follows edits. \
         No completion. With no server, the toolbar says how to install one; which server, or none: Settings > Language servers. \
         C/C++ needs compile_commands.json or compile_flags.txt in the project to know its headers.",
    ),
    (
        "Memos (Ctrl+Shift+M)",
        "The + on the editor's tab row makes a memo; the tab list beside it (N tabs ▾, or the palette's Open memo…) finds, opens and deletes them. The list has every open tab by its kind (Files, Git, Tools) and every memo below, found by one search. They are \
         Markdown files under data/memos, saved as they are typed. A memo's tab is named by its first line; closed empty, it is deleted.",
    ),
    (
        "Remote hosts (Ctrl+Shift+N)",
        "user@host or a Host of ~/.ssh/config. The terminal is ssh as it is; the file panel, editor, grep and process table are served over \
         ssh by a Python agent. Nothing is left on the remote disk (the shell integration and the agent run in memory only). Keys and \
         ssh-agent are best: weft then never holds a password. A host's key not seen before is shown in weft's window with its fingerprint, \
         to trust or not.",
    ),
    (
        "Remote helpers",
        "wls [DIR] = a sortable table of files, CMD | wtable = a command's columns as a table, wchoose a b c = a list to choose from, \
         wprogress = a progress bar, wopen FILE [LINE] = open in the local editor, wnotify MSG = a notification, wclip = copy to this \
         computer's clipboard.",
    ),
    (
        "Apps that use the mouse",
        "In an app that asks for the mouse (nvim with mouse=a, vim, htop, tmux), drags and right-clicks go to the app; with Shift they are \
         weft's selection / weft's menu. Elsewhere they are weft's, Shift or not. In Neovim 0.10+ over ssh, \"+y copies to this computer's \
         clipboard (OSC 52). A program there reading the clipboard (\"+p) is asked of you each time: Enter gives it, Esc does not.",
    ),
    (
        "Layout and looks",
        "Drag a panel's handle (⋮⋮) anywhere, and its edges to size it. The side panel and the editor split with the button beside the handle \
         (click = below, right-click = to the right; each side panel its own tab, each editor its own file); the x beside it closes that one of \
         several, the last is hidden (an editor's files kept open; Ctrl+Shift+B / Ctrl+Shift+J brings it back); its bar minimizes it into the status bar (a click there brings it back where it was). \
         The terminal minimizes too, by its tab bar's – (or the status bar's terminal button): the status bar says its session, ▴ picks another (still minimized), \
         a click on the name brings it back. An editor tab or a side panel view dragged off its strip onto a panel opens a new editor (side panel) there. \
         A pane alone has a title bar too. Drag a terminal pane's header to \
         another pane's edge (split that way) or middle (swap). Tabs: Alt+1…8 / Alt+9 (the last; ⌘1…9 on a Mac), Ctrl+Tab / Ctrl+Shift+Tab, Ctrl+F4 closes one (⌘W on a Mac), in the panel the keyboard is in (the terminal, an editor, the side panel; its views do not close); the count at the tab row's end (3 tabs ▾, Ctrl+Shift+A) lists every tab (whole names, to find one, switch to it or close it). A tab's name: double-click it, or Rename tab… on a right click (empty: its host and folder). Split panes' size: \
         Alt+Shift+←↑→↓. The window's buttons start the status bar: ☰ every command, the terminal, the side panel, the editor, the palette, ?, Aa = the terminal's font and the icon font (built-in Nerd Font, data/fonts, installed fonts), sun/moon = \
         the theme. In the status bar, the bell at the right end = the messages shown before, A− A+ = text size, − % + = zoom. Help, Settings, Keyboard shortcuts and the serial log open in the editor as a tab by the editor button in their title bar (the tab's button makes a popup again, its × closes them). A character the fonts lack (another script) is drawn with a font \
         installed on this computer that has it.",
    ),
    (
        "Records and passwords (Privacy…)",
        "Finished commands and their output, command history, weft's log and the agent's log: each on or off, how long they are kept and how \
         big they may grow. Keys typed are written nowhere, and a command typed with a space first is left out. ssh passwords are never \
         written to disk: kept encrypted in memory (the key changed now and then), and handed to ssh by a ticket used once.",
    ),
    (
        "Shells",
        "Where a remote host has tmux 3.0 or newer, its terminals go on when weft closes or the connection is lost (a checkbox in the palette's Shells… turns it off for a host): \
         they come back as the same shell, with what it did meanwhile. Nothing of tmux's own is seen. Closing a tab ends its shell; those left are listed in Shells…. To end them all as weft closes: the palette's Close weft and end its remote terminals. \
         The local shell: PowerShell 7 / Windows PowerShell / cmd / nushell on Windows; the login shell or the one chosen on macOS and Linux \
         (the palette's Shells…). bash, zsh, fish and PowerShell know weft's command blocks and the folder exactly through its integration, \
         and weft's runs empty the line in any editing mode (vi or emacs). Other shells are guessed.",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The help is whole in both languages: the same topics and keys, each
    /// written in its language (no Korean left in the English).
    #[test]
    fn the_help_is_in_korean_and_english() {
        assert_eq!(KEYS_KO.len(), KEYS_EN.len());
        assert_eq!(FEATURES_KO.len(), FEATURES_EN.len());
        let hangul = |s: &str| s.chars().any(|c| ('\u{AC00}'..='\u{D7A3}').contains(&c));
        assert!(KEYS_EN.iter().chain(FEATURES_EN).all(|(a, b)| !hangul(a) && !hangul(b)), "English with no Hangul");
        assert!(FEATURES_KO.iter().all(|(_, b)| hangul(b)), "Korean");
        assert!(korean("ko") && !korean("en"));
        assert_eq!(keys(true), KEYS_KO);
        assert_eq!(features(false), FEATURES_EN);
    }
}
