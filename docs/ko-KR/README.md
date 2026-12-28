# maa-cli 사용 가이드

maa-cli는 Linux, macOS, Windows에서 사용할 수 있는 [MAA](https://github.com/MaaAssistantArknights/MaaAssistantArknights/) 명령줄 도구입니다.

명일방주 메인 화면에서 `maa fight 1-7 --times 1`을 실행하면 MAA가 대리 지휘로 1-7을 한 번 클리어합니다. 기반시설 교대, 작전, 공개모집, 보상 수령을 하나의 작업 파일에 작성해 명령 하나로 순서대로 실행하거나 매일 정해진 시간에 실행할 수도 있습니다.

## 처음 시작하기

1. [maa-cli와 MaaCore 설치](01-install.md). 터미널에서 maa-cli로 명령을 내리면 MaaCore가 게임 화면을 인식하고 터치 입력을 보냅니다.
2. [기기 연결 및 첫 작업 실행](02-quickstart.md). 게임을 실행하고 1-7을 돌아본 다음 일일 작업을 조합해 보세요.

0.7 버전을 사용 중이라면 먼저 [업그레이드 가이드](09-migration.md)에서 변경해야 할 명령과 설정을 확인하세요.

AI 에이전트에 설치와 설정을 맡기려면 다음과 같이 요청하세요.

```text
https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/docs/agent.md 문서를 읽고 maa-cli 설정을 도와줘.
```

## 일상적인 사용법

| 하려는 일 | 참고 문서 |
| --- | --- |
| 스테이지 반복, 공략 실행, 작업 결과 확인 | [명령어](05-commands.md)에서 기본 작업, 자주 쓰는 옵션, 로그 위치를 확인하세요. |
| 날짜나 이벤트에 따라 스테이지 선택, 여러 계정의 작업 구성 | [사용자 지정 작업](06-tasks.md)에서 작업 파일을 작성하고 `maa run`으로 실행하는 방법을 알아보세요. |
| 매일 예약 실행, 터미널을 닫은 뒤에도 계속 실행 | [예약 실행 및 백그라운드 서비스](07-background.md)에서 일정 관리, 진행 상황 확인, 작업 취소 방법을 확인하세요. |

## 설정 및 관리

- [설정](03-profile.md): 설정 파일 위치, 게임 클라이언트와 계정 선택, 데이터 전송 설정
- [기기](04-devices.md): 실물 기기와 에뮬레이터 연결, 에뮬레이터 실행 방식, 화면 캡처 및 터치 설정
- [업데이트](08-update.md): maa-cli, MaaCore, 게임 리소스 개별 업데이트, 업데이트 채널과 다운로드 경로 선택
- [0.7에서 업그레이드](09-migration.md): 이전 설정 변환 및 WPF GUI 작업 가져오기
- [자주 묻는 질문](10-faq.md): 연결, 설정, 다운로드 문제 해결 및 개발자에게 문제 제보
