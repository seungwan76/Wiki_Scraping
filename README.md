# Wiki.js Scraper & Viewer

**Tauri 2.x · Rust · React 19 · TypeScript · Tailwind CSS v4**로 제작된 Windows 데스크톱 애플리케이션입니다.  
대상 Wiki.js 서버의 모든 페이지를 GraphQL API로 수집하여 **Markdown(`.md`)**과 **HTML(`.html`)** 파일로 계층 구조를 유지하며 저장하고, 오프라인에서도 내보낸 `.json` / `.js` 파일을 열어 열람·검색·재내보내기할 수 있습니다.

---

## 주요 기능

- **동적 GraphQL 연결**
  - 대상 Wiki.js 서버 URL 자동 정규화 (`http://host:port` 또는 `https://wiki.example.com` → `<BASE_URL>/graphql`)
  - API Key 입력(보기/숨김 토글) 및 비워둘 경우 공개(Public) 접근 지원
  - **연결 테스트**로 수집 전 서버 응답, 총 페이지 수, 인증 오류(401/403) 즉시 확인
- **`.env` 파일 자동 참조**
  - 실행 파일(`wikijs-scraper.exe`)과 동일한 폴더에 `.env` 파일이 있으면 `WIKI_API_KEY`를 자동으로 읽어 마스킹 상태로 불러옵니다.
  - `.env` 파일이 없으면 기존처럼 UI에서 직접 API Key를 입력하거나 공개 접근으로 사용할 수 있습니다.
  - `.env`에서 자동 로드된 API Key는 보안상 `localStorage`에 중복 저장되지 않습니다.
- **안정적인 비동기 스크래핑 (Rust)**
  - `pages.list(orderBy: PATH)` 및 `pages.single(id: $id)` GraphQL 쿼리 사용
  - 요청 간 지연(Rate Limiting, `ms`), 타임아웃, 실패 시 최대 3회 지수 백오프 재시도
  - 작업 중지 지원, 실시간 진행률 바 및 로그 콘솔 제공
  - 수집 완료 후 **[저장 폴더]** 버튼으로 Windows 탐색기에서 즉시 열기
- **듀얼 포맷 저장 & 일괄 내보내기**
  - `md/<path>.md`: YAML Frontmatter(`id`, `title`, `path`, `locale`, `updatedAt`, `tags`) + 원본 Markdown `content` (이미지 URL은 `assets/` 상대 경로로 자동 치환)
  - `html/<path>.html`: 기본 스타일 CSS가 포함된 독립 HTML 문서 + 렌더링된 `render` (이미지 URL은 `assets/` 상대 경로로 자동 치환)
  - `assets/...`: 본문에 포함된 모든 이미지를 중복 없이 자동 다운로드하여 저장 (동일 출처 이미지 요청 시 `Authorization: Bearer <API_KEY>` 헤더 자동 포함, ZIP 내보내기에도 전체 포함)
  - 앱 내부 미리보기에서도 다운로드된 로컬 이미지를 자동으로 인라인 렌더링하여 표시
  - 네이티브 저장 다이얼로그로 개별 `.md`/`.html` 및 전체 `.zip` / `.json` / `.js`(`window.WIKI_DATA = ...;`) 내보내기
- **오프라인 뷰어 & 파일 불러오기**
  - 상단 **[파일 열기]** 버튼 또는 화면 Drag & Drop으로 `.json` / `.js` 파일 로드
  - `window.WIKI_DATA = ...`, `const data = ...`, `export default ...` 선언부를 안전하게 제거하고 파싱하는 통합 로더
  - 제목·경로·본문 실시간 검색, 최상위 경로별 그룹 목록, HTML 렌더링 / Markdown 원문 탭 전환

---

## `.env` 설정 방법 (선택)

`wikijs-scraper.exe`와 **같은 폴더**에 `.env` 파일을 생성하고 아래 형식으로 `WIKI_API_KEY`를 입력하세요.

```env
WIKI_API_KEY=your_wikijs_api_key_here
```

- 앱 시작 시 `<실행파일 폴더>\.env` → 현재 작업 폴더(`.\.env`) → 상위 폴더(`..\.env`) 순서로 탐색합니다.
- 값이 따옴표(`"..."` 또는 `'...'`)로 감싸져 있거나 `export WIKI_API_KEY=...` 형식이어도 자동으로 처리됩니다.
- `.env` 파일이 없어도 오류 없이 정상 실행되며, UI 입력창에서 직접 API Key를 입력할 수 있습니다.
- 보안을 위해 `.env` 파일은 Git 저장소나 외부 배포 패키지에 포함하지 마세요.

---

## 저장 폴더 구조

스크래핑을 실행하면 실행 위치 기준으로 아래와 같이 저장됩니다.

```text
exported_wiki/
└── <호스트명_타임스탬프>/
    ├── assets/
    │   └── <이미지 파일들>
    ├── md/
    │   └── <path>.md
    ├── html/
    │   └── <path>.html
    ├── wiki_data.json
    └── wiki_data.js
```

---

## 설치 및 실행 파일

빌드 산출물은 아래 경로에 생성됩니다.

| 구분 | 경로 |
| --- | --- |
| 단독 실행 파일 (무설치) | `src-tauri/target/release/wikijs-scraper.exe` |
| NSIS 설치 파일 (권장) | `src-tauri/target/release/bundle/nsis/Wiki.js Scraper_1.0.0_x64-setup.exe` |
| MSI 설치 파일 | `src-tauri/target/release/bundle/msi/Wiki.js Scraper_1.0.0_x64_en-US.msi` |

---

## 개발 및 빌드 (Windows PowerShell)

### 사전 요구 사항
- **Node.js** 18+ / npm
- **Rust** 1.90.0+ (MSVC toolchain)
- **Microsoft Edge WebView2 Runtime** (Windows 11 기본 포함)

### GitHub 클론 후 바로 빌드 (권장)

```powershell
# node_modules가 없으면 자동으로 npm ci(또는 npm install)를 먼저 실행한 뒤
# Clean Build를 수행하여 release\ 폴더에 최종 바이너리와 .env만 남깁니다.
.\build-clean.ps1
```

- (선택) `.env.example`을 복사해 `.env`로 만들고 `WIKI_API_KEY`를 입력해 두면 `release\.env`까지 자동 포함됩니다.

### 명령어

```powershell
# 의존성 수동 설치 (개발 모드 등 별도 실행 시)
npm install

# 개발 모드 실행 (Vite HMR + Tauri 창)
npx tauri dev

# 프론트엔드 타입 체크 및 빌드
npm run build

# Windows 단독 실행 파일만 빌드 (wikijs-scraper.exe)
npx tauri build --no-bundle

# Windows 실행 파일 + NSIS/MSI 설치 파일 전체 빌드
npx tauri build

# Clean Build (중간 빌드 산출물 자동 삭제, 최종 바이너리와 .env만 ./release에 유지)
npm run build:clean
# 또는 직접 실행: .\build-clean.ps1
```

> **참고 (`rustc 1.90.0` 호환성)**  
> 현재 프로젝트는 `rustc 1.90.0` 환경에서 바로 빌드되도록 `tauri = 2.5.1`, `tauri-build = 2.2.0`, `tauri-plugin-dialog = 2.2.2` 및 대응하는 NPM 패키지 버전(`@tauri-apps/api@2.5.0`, `@tauri-apps/plugin-dialog@2.2.2`)으로 고정되어 있습니다.

---

## 프로젝트 구조

```text
Wiki_Scraping/
├── index.html                  # Vite 엔트리 HTML
├── package.json                # NPM 스크립트 및 의존성
├── tsconfig.json               # TypeScript 설정
├── vite.config.ts              # Vite + React + Tailwind v4 설정
├── README.md                   # 프로젝트 안내 문서
├── src/                        # React 19 + TypeScript 프론트엔드
│   ├── main.tsx
│   ├── index.css               # Tailwind CSS v4 엔트리
│   ├── types.ts                # Tauri IPC 및 데이터 모델 타입
│   ├── App.tsx                 # 메인 UI 및 상태/IPC 제어
│   └── utils/
│       └── wikiData.ts         # .json/.js 통합 파서, MD/HTML 문서 생성기
└── src-tauri/                  # Tauri 2.x + Rust 백엔드
    ├── Cargo.toml              # 패키지명: wikijs-scraper (→ wikijs-scraper.exe)
    ├── tauri.conf.json         # Tauri 창/번들 설정
    ├── capabilities/
    │   └── default.json        # Tauri 권한 설정 (core, dialog)
    ├── icons/                  # 앱 아이콘 리소스
    └── src/
        ├── main.rs             # 실행 엔트리포인트
        ├── lib.rs              # Tauri 커맨드 & .env 자동 로더
        ├── models.rs           # 요청/응답/상태 구조체
        ├── scraper.rs          # GraphQL 클라이언트, 재시도, 스크래핑 루프
        └── export.rs           # 경로 정규화, MD/HTML/ZIP 내보내기
```

---

## 보안 안내

- API Key는 로그 파일, 상태 응답, 콘솔 출력에 평문으로 남지 않고 항상 마스킹(`xxxx****yyyy`) 처리됩니다.
- `.env` 파일은 실제 키 값을 포함하므로 배포 시 사용자 환경에 별도로 배치하세요.
