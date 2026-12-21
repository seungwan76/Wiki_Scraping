# 역할 및 목표
너는 데스크톱 앱 및 데이터 수집 전문 개발자다. 사용자가 Windows 데스크톱 앱 UI에서 **대상 Wiki.js 서버 주소(URL)**와 **API Key**(또는 동일 폴더의 `.env`)를 입력하면, 해당 Wiki.js 인스턴스의 모든 페이지와 본문 내 **이미지 파일**을 GraphQL API 및 HTTP로 수집하여 **Markdown(`.md`)**, **HTML(`.html`)**, **이미지(`assets/`)** 파일로 계층 구조를 유지하며 저장·관리·열람할 수 있는 완전한 **Windows 데스크톱 애플리케이션** 코드를 작성하라.

# 기술 스택 (필수)
- **Tauri 2.x** (Windows 데스크톱 셸, NSIS `.exe` 및 MSI `.msi` 번들링)
- **Rust** (`tokio`, `reqwest (rustls-tls)`, `serde`, `serde_json`, `chrono`, `url`, `zip`, `regex`, `base64`, `anyhow`)
- **React 19** + **TypeScript** + **Vite**
- **Tailwind CSS v4** (`@tailwindcss/vite`)
- **네이티브 다이얼로그**: `@tauri-apps/plugin-dialog` (파일 열기/저장 다이얼로그)
- **아이콘**: `lucide-react`
- **실행 파일명**: `wikijs-scraper.exe` (`Cargo.toml` 패키지명: `wikijs-scraper`, 라이브러리명: `wikijs_scraper_lib`)
- **`rustc 1.90.0` 호환 버전 고정**:
  - Rust: `tauri = "=2.5.1"`, `tauri-build = "=2.2.0"`, `tauri-plugin-dialog = "=2.2.2"` (하위 `tauri-codegen`/`tauri-macros`/`tauri-plugin` `2.2.0`, `tauri-runtime`/`tauri-runtime-wry` `2.6.0`, `tauri-utils` `2.4.0`)
  - NPM: `@tauri-apps/api: "2.5.0"`, `@tauri-apps/plugin-dialog: "2.2.2"`

# 동적 연결, `.env` 자동 참조 및 API 명세
- **`.env` 파일 자동 참조**:
  - 앱 시작 시 `<실행파일 폴더>\.env` → 현재 작업 폴더(`.\.env`) → 상위 폴더(`..\.env`) 순서로 `WIKI_API_KEY`를 탐색한다.
  - UTF-8 BOM, 빈 줄/`#` 주석, `export ` 접두사, 따옴표(`"..."`, `'...'`) 감싸기를 안전하게 처리한다.
  - `.env`에서 키를 찾은 경우 UI에 마스킹 배지(`.env 자동 로드 (xxxx****yyyy)`)를 표시하고 입력창에 반영하되, 보안상 `localStorage`에는 중복 저장하지 않는다.
  - `.env` 파일이 없으면 기존과 동일하게 사용자가 UI에서 API Key를 직접 입력하거나 비워두어 공개(Public) 접근으로 사용한다.
- **사용자 입력 기반 연결**:
  - 대상 서버 URL: 사용자가 UI에서 입력 (예: `http://10.10.70.75:8080` 또는 `https://wiki.example.com`). 끝 슬래시(`/`) 및 `/graphql` 유무를 자동 정규화하여 `<BASE_URL>/graphql` 엔드포인트를 구성한다.
  - API Key: 사용자가 UI에서 입력 (마스킹 처리 및 보기/숨기기 토글 지원). 입력된 경우 `Authorization: Bearer <API_KEY>` 헤더를 포함하고, 비어 있으면 공개(Public) 접근으로 요청한다.
  - 연결 테스트 기능: 스크래핑 시작 전 입력된 URL과 API Key로 경량 쿼리를 호출하여 연결 성공 여부, 총 페이지 수, 인증 오류(401/403) 등을 즉시 피드백한다.
- **사용 GraphQL 쿼리**:
  1. 전체 목록 조회:
     ```graphql
     query {
       pages {
         list(orderBy: PATH) {
           id
           path
           locale
           title
           description
           updatedAt
         }
       }
     }
     ```
  2. 개별 페이지 상세 조회 (Markdown + HTML 동시 추출):
     ```graphql
     query ($id: Int!) {
       pages {
         single(id: $id) {
           id
           path
           locale
           title
           description
           content
           render
           contentType
           createdAt
           updatedAt
           tags { tag }
         }
       }
     }
     ```

# 시스템 아키텍처 요구사항

## 1. Rust / Tauri 2.x 백엔드 (`src-tauri/src/`)
- **`main.rs` / `lib.rs`**: Tauri 2.x 커맨드 등록 및 상태(`Arc<RwLock<AppState>>`) 관리
  - `get_env_config`: `.env`에서 `WIKI_API_KEY` 탐색 및 마스킹 정보 반환
  - `test_connection`: URL/API Key 연결 테스트
  - `start_scrape` / `stop_scrape` / `get_scrape_status` / `get_pages`: 비동기 수집 제어 및 상태·로그 조회
  - `read_text_file` / `write_text_file`: 로컬 `.json`/`.js` 읽기 및 저장
  - `export_zip` / `export_page_file`: `.zip` 및 개별 `.md`/`.html` 저장
  - `inline_local_assets`: 미리보기 iframe(`srcDoc`) 내부의 로컬 `assets/` 이미지 `src`를 `data:<mime>;base64,...` URI로 변환
  - `open_output_folder`: Windows 탐색기(`explorer`)로 수집 출력 폴더 열기
- **`scraper.rs` (비동기 수집 엔진)**:
  - API Key를 로그·응답·UI에 평문으로 노출하지 않고 항상 마스킹(`xxxx****yyyy`) 처리
  - `reqwest::Client` 비동기 호출, 요청 간 딜레이(Rate Limiting), 타임아웃, 실패 시 최대 3회 지수 백오프 재시도
  - 수집 진행률(전체 페이지 수, 완료 수, 실패 목록, **이미지 다운로드/실패 수**, 실시간 로그 최대 1,000건 유지) 및 작업 중지 지원
- **`images.rs` (이미지 추출·다운로드·치환)**:
  - Markdown(`![alt](url)`, `![alt](<url> "title")`) 및 HTML(`<img src="...">`)에서 이미지 URL을 모두 추출 (`data:`, `blob:`, `#`, `mailto:`, `javascript:` 및 이미 치환된 `assets/` 경로 제외)
  - 절대 URL(`http://`, `https://`, `//`)과 상대 URL(`/uploads/...`, 페이지 경로 기준 상대 경로)을 모두 정확히 해석
  - 동일 출처(Origin) 이미지 요청 시 `Authorization: Bearer <API_KEY>` 헤더 자동 포함 (비공개 업로드 이미지 지원)
  - URL별 중복 다운로드 방지 캐시, 실패 시 최대 2회 지수 백오프 재시도, 확장자가 없는 URL의 `Content-Type` 기반 확장자 부여, 퍼센트 디코딩 및 Windows 안전 경로 정제
  - 외부 호스트 이미지는 `assets/external/<host>/...` 아래에 분리 저장
  - 저장되는 `md/<path>.md` 및 `html/<path>.html`의 폴더 깊이에 맞춰 이미지 참조를 `../assets/...`, `../../assets/...` 등 정확한 상대 경로로 자동 치환
- **`export.rs` (저장 및 내보내기)**:
  - 수집 결과를 로컬 출력 폴더(`./exported_wiki/<호스트명_타임스탬프>/`)에 아래 구조로 저장:
    ```text
    exported_wiki/
    └── <호스트명_타임스탬프>/
        ├── assets/          # 다운로드된 이미지 파일 전체
        ├── md/<path>.md     # YAML Frontmatter(id, title, path, locale, description, contentType, createdAt, updatedAt, tags) + 치환된 content
        ├── html/<path>.html # 기본 CSS 포함 독립 HTML 문서 + 치환된 render
        ├── wiki_data.json   # 메타데이터 및 본문 전체 JSON
        └── wiki_data.js     # window.WIKI_DATA = ...;
    ```
  - **`.zip` 일괄 내보내기**: `md/`, `html/`, **`assets/`**, `wiki_data.json`, `wiki_data.js` 전체 포함
  - **개별 `.md` / `.html` 내보내기** 및 **`.json` / `.js` 내보내기** 지원

## 2. React 19 + TypeScript + Tailwind CSS v4 프론트엔드 (`src/`)
- **상단 툴바**: 연결/제어 패널 접기·펼치기, **[파일 열기 (.json/.js)]** (네이티브 다이얼로그), **[저장 폴더]**, 전체 **ZIP / JSON / JS** 내보내기
- **연결 설정 패널**: 대상 서버 URL 입력창, 요청 간격(`ms`) 입력창, API Key 입력창(보기/숨김 토글 및 `.env` 자동 로드 배지), 선택적 로컬 저장(`localStorage` 저장 체크박스 및 초기화 버튼), **[연결 테스트]** 버튼 및 결과 배너
- **수집 제어 패널**: **[전체 스크래핑 시작]** / **[중지]** 버튼, 상태 배지, 실시간 진행률 바(페이지 수 + 실패 수 + **이미지 수 + 실패 수**), 현재 처리 페이지 표시, 실시간 로그 콘솔
- **탐색 및 미리보기 분할 뷰**:
  - 좌측: 제목·경로·본문 실시간 검색, 최상위 경로별 그룹 목록
  - 우측: **HTML 렌더링** / **Markdown 원문** 탭 전환, 메타데이터·태그 칩 표시, 개별 `.md` / `.html` 저장 버튼
  - `iframe srcDoc` 미리보기 시 `inline_local_assets`를 호출하여 로컬 `assets/` 이미지를 즉시 인라인 렌더링
- **로컬 데이터 불러오기**:
  - 네이티브 파일 선택 및 Drag & Drop으로 **`.json`과 `.js` 모두** 로드
  - `.js`의 `window.WIKI_DATA = ...`, `globalThis.* = ...`, `const/let/var ... = ...`, `export default ...` 선언부를 안전하게 제거 후 JSON 파싱하는 통합 로더(`src/utils/wikiData.ts`)
  - 로컬 `wiki_data.json`/`wiki_data.js` 열기 시 같은 폴더의 `assets/`를 자동 참조하여 오프라인에서도 이미지 미리보기 지원

## 3. Clean Build, 배포 및 GitHub 정리 요구사항
- **Clean Build 스크립트 (`build-clean.ps1`, `npm run build:clean`)**:
  1. 기존 `.env` 보존 (프로젝트 루트 `.env` 유지, 없으면 `release\.env` 백업)
  2. 빌드 전 `dist/`, `src-tauri/target/`, `src-tauri/gen/schemas/`, `release/` 정리
  3. `npx tauri build` 실행 (프론트엔드 `tsc --noEmit && vite build` + Windows `wikijs-scraper.exe` + NSIS `.exe` + MSI `.msi`)
  4. 최종 Windows 바이너리(`wikijs-scraper.exe`, NSIS setup `.exe`, MSI `.msi`)와 `.env`만 `release\` 폴더에 유지
  5. 빌드 완료 후 중간 산출물(`dist/`, `src-tauri/target/`, `src-tauri/gen/schemas/`) 전부 삭제
- **GitHub 저장소 정리**:
  - `README.md`: 기능, `.env` 설정, 출력 구조, 설치·실행·빌드(Clean Build 포함), 프로젝트 구조, 보안 안내 작성
  - `.env.example`: `WIKI_API_KEY=your_wikijs_api_key_here` 템플릿 제공
  - `.gitignore`: `.env`, `.env.*` (`!.env.example`), `node_modules/`, `dist/`, `target/`, `release/`, `debug/`, `bundle/`, `src-tauri/target/`, `src-tauri/gen/schemas/`, `*.exe`, `*.msi`, `*.dll`, `*.pdb`, `exported_wiki/`, `*.zip`, `wiki_data.json`, `wiki_data.js` 등 제외
  - Windows에서 사용하지 않는 모바일/Store 아이콘 리소스는 제거하고 필수 아이콘(`32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.ico`, `icon.png`)만 유지

# 출력 형식 요구사항
1. 프로젝트 디렉토리 구조와 설치·실행·Clean Build 방법(Windows PowerShell 기준 명령어 포함)을 제시한다.
2. 생략(`...`) 없이 즉시 빌드·실행 가능한 전체 코드를 파일별로 제공한다:
   - `package.json`, `vite.config.ts`, `tsconfig.json`, `index.html`, `build-clean.ps1`, `.gitignore`, `.env.example`, `README.md`
   - `src/`: `main.tsx`, `index.css`, `types.ts`, `App.tsx`, `utils/wikiData.ts`
   - `src-tauri/`: `Cargo.toml`, `build.rs`, `tauri.conf.json`, `capabilities/default.json`, `src/main.rs`, `src/lib.rs`, `src/models.rs`, `src/scraper.rs`, `src/images.rs`, `src/export.rs`
