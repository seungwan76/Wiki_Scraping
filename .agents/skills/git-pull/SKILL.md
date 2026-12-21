---
name: git-pull
description: >-
  Use this skill when the user enters "git-pull" or asks to fetch and pull the latest changes from the remote GitHub repository safely.
---

# git-pull

원격 저장소(`origin`)에서 최신 변경 사항을 안전하게 받아 현재 브랜치에 반영합니다.

## 실행 단계

1. **로컬 작업 트리 및 브랜치 확인**
   ```powershell
   git status -s
   git branch --show-current
   git remote -v
   ```
   - 커밋되지 않은 로컬 변경 사항이 있으면 덮어쓰기 위험이 있으므로 먼저 사용자에게 알리거나 `git stash` 여부를 확인합니다.
2. **최신 변경 사항 가져오기**
   ```powershell
   git fetch origin
   git pull --ff-only origin <현재_브랜치>
   ```
   - `--ff-only`가 실패(분기됨)하면 임의로 강제 병합하지 말고 `git status` / `git log --oneline -n 5`를 확인하여 rebase 또는 merge 방식을 사용자에게 확인합니다.
3. **결과 검증 및 안내**
   - `git log -n 3 --oneline`으로 새로 반영된 커밋 목록을 보여줍니다.
   - `package.json` 또는 `package-lock.json`이 변경된 경우 `npm ci` 실행을 안내합니다.
   - 인증 대기 또는 네트워크 오류가 발생하면 사용자에게 직접 실행할 `git pull` 명령어를 안내합니다.
