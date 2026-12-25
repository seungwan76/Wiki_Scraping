---
name: git-push
description: >-
  Use this skill when the user enters "git-push" or asks to stage, commit, and push local changes to the remote GitHub repository safely.
---

# git-push

현재 저장소의 변경 사항을 안전하게 점검하고 커밋한 뒤 원격 저장소(`origin`)로 푸시합니다.

## 실행 단계

1. **Git 저장소, 현재 브랜치 및 원격 확인**
   워크스페이스 루트가 Git 저장소가 아니라면 `Wiki_Scraping/` 등 하위 프로젝트 폴더에 `.git`이 있는지 확인한 뒤 해당 경로에서 실행합니다.
   ```powershell
   git rev-parse --show-toplevel
   git branch --show-current
   git status --short --branch
   git remote -v
   ```
   - 현재 프로젝트에 Git 저장소가 없으면 중단하고 사용자에게 알립니다.
   - `git branch --show-current` 출력을 `<현재_브랜치>`로 사용합니다. 결과가 비어 있으면(detached `HEAD`) 중단하고 어느 브랜치로 push할지 사용자에게 확인합니다.
   - 필요 시 `git rev-parse --abbrev-ref --symbolic-full-name "@{u}"`로 upstream을 확인하여 `origin/<현재_브랜치>`와 다르면 먼저 사용자에게 확인합니다.
   - 변경 사항과 미푸시 커밋(`ahead 0`)이 모두 없으면 사용자에게 알리고 중단합니다.
2. **보안 점검 (필수)**
   - `.env`, API Key, `node_modules/`, `release/`, `target/`, `dist/`, `*.exe`, `*.msi` 등 `.gitignore` 대상 파일이 스테이징 목록에 포함되지 않았는지 확인합니다.
   - 만약 실수로 추적 중이라면 즉시 언스테이징(`git restore --staged <파일>`)하고 사용자에게 알립니다.
3. **변경 사항 스테이징 및 커밋**
   - 변경된 파일이 있을 경우에만 스테이징하고 의미 있는 한국어 또는 영어 커밋 메시지로 커밋합니다.
   ```powershell
   git add -A
   git commit -m "<변경 내용 요약>"
   ```
   - 사용자가 커밋 메시지를 지정하지 않으면 `git diff --cached --stat`을 바탕으로 간결한 메시지를 작성합니다.
4. **원격 푸시**
   - 현재 브랜치에 upstream이 없으면 `-u` 옵션으로 푸시합니다.
   ```powershell
   git push -u origin <현재_브랜치>
   ```
   - 인증 대기 등으로 지연되거나 실패하면 중단하고 사용자에게 직접 PowerShell에서 실행할 `git push` 명령어를 안내합니다.
5. **결과 검증**
   - `git log -1 --format="%h %an <%ae> %s"` 및 `git status -s`로 커밋·푸시 결과를 보고합니다.
