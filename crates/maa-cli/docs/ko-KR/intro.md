# 소개

maa-cli는 [MAA][maa-home]의 명령줄 도구입니다. MaaCore를 사용하여 명일방주의 일일 작업을 자동으로 수행합니다. 그래픽 인터페이스가 필요 없고 Linux, macOS, Windows에서 동작하며, 스크립트나 예약 작업에서도 사용할 수 있습니다.

## 기능

- **사전 정의 작업**: 명령 하나로 작업 하나를 실행합니다. 예를 들어 `maa fight 1-7`로 스테이지를 반복하고, `maa copilot prts://12345`로 자동지휘 파일에 따라 전투합니다.
- **사용자 정의 작업**: 일일 작업을 파일 하나에 작성하고 `maa run daily`로 차례대로 실행합니다. 요일, 시간, 이벤트에 따라 실행할 작업을 정하고, 스테이지 같은 매개변수를 실행 중에 입력하며, 여러 계정에 차례대로 로그인할 수 있습니다.
- **다양한 기기**: Android 에뮬레이터와 실제 기기, macOS의 PlayCover, Linux의 Waydroid를 지원합니다. 게임을 자동으로 시작하고, 연결이 끊어지면 다시 로그인할 수 있습니다.
- **설치와 업데이트**: MaaCore와 리소스, maa-cli 자체를 설치하고 업데이트합니다.

## 빠른 미리보기

```bash
maa install                # MaaCore와 리소스 설치
maa init                   # 게임 클라이언트와 연결 방식 선택
maa startup                # 게임을 시작하고 로그인
maa fight 1-7 --times 1    # 1-7을 한 번 실행
```

## 문서

- [설치](install.md): maa-cli와 MaaCore 설치, 첫 작업 실행
- [사용법](usage.md): 작업 실행, 결과와 로그 확인, 업데이트
- [설정](config.md): 설정 디렉터리와 profile(클라이언트, 기기, 보고)
- [사용자 정의 작업](tasks.md): 작업 파일 작성(조건, 입력, 여러 계정)
- [CLI 설정](cli-config.md): 업데이트 채널, 다운로드 주소, 리소스 업데이트 방식
- [0.7에서 업그레이드](migration.md): 호환되지 않는 변경 사항, v1 설정과 WPF GUI 작업의 마이그레이션
- [자주 묻는 질문](faq.md)

[maa-home]: https://github.com/MaaAssistantArknights/MaaAssistantArknights/
