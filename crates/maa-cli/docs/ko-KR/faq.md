# 자주 묻는 질문

## 기기에 연결할 수 없음

1. 에뮬레이터와 게임이 켜져 있는지 확인합니다. `maa startup`을 제외한 사전 정의 작업은 게임을 시작하지 않습니다.
2. ADB로 연결할 때는 `adb devices`를 실행하여 기기가 표시되고 상태가 `device`인지 확인합니다. 기기가 표시되지 않으면 먼저 `adb connect <주소>`를 실행합니다. [에뮬레이터의 포트][emulator-ports]가 profile의 `address`와 다를 수 있으며, 에뮬레이터를 여러 개 실행하면 포트가 각각 다릅니다.
3. PlayCover를 사용할 때는 MaaTools가 활성화되어 있고 `address`의 포트가 게임 창의 제목 표시줄에 표시된 것과 같은지 확인합니다. 게임 창이 화면보다 크면 PlayTools가 이미지를 제공하지 못할 수 있습니다. macOS 해상도를 높이거나 PlayCover에서 게임 해상도를 낮추세요.
4. 해상도를 16:9 비율, 1280x720 이상으로 설정합니다. 로그에 `UnsupportedResolution`이 있으면 지원하지 않는 해상도입니다.
5. `-vv`를 추가하여 다시 실행하거나 [MaaCore의 로그](usage.md#maacore의-로그)를 확인합니다.

## There is no profile `default`

아직 profile을 만들지 않았습니다. `maa init`을 실행하고 안내에 따라 게임 클라이언트와 기기 종류를 선택하세요. 다른 이름의 profile이 있으면 `-p <이름>`으로 선택합니다.

## uses config v1, but config v2 is required

Profile이 이전 v1 형식을 사용합니다. `maa fight` 등의 사전 정의 작업은 v2만 지원합니다. [v1 설정 마이그레이션](migration.md#v1-설정-마이그레이션)을 참고하세요.

## has no effect any more, please remove it

0.8은 `overlays/`의 파일을 더 이상 읽지 않습니다. 이성 회복제의 개수 같은 제한이 모르는 사이에 무효가 되는 것을 막기 위해 해당하는 사전 정의 작업에서 오류가 발생합니다. 필요한 매개변수를 명령줄이나 [사용자 정의 작업](tasks.md)에 작성한 다음 이 파일을 삭제하세요.

## the activities of the game are unknown

`on_side_story` 조건을 사용하려면 이벤트 정보가 필요합니다. `maa hot-update`를 실행하여 다운로드하세요. 보통은 작업을 실행할 때 자동으로 업데이트되지만 `--dry-run`은 업데이트하지 않습니다.

## 작업의 진행 상황이 보이지 않음

기본적으로 경고와 오류만 출력합니다. `-v`를 추가하면 진행 상황을 출력합니다. [로그](usage.md#로그)를 참고하세요.

## 작업 실패

`Stuck at …`은 MaaCore가 기다리던 단계를 표시합니다. 요약 끝에 나온 디렉터리에서 실패한 시각의 스크린샷을 확인하세요. 인식 및 클릭 기록은 [MaaCore의 로그](usage.md#maacore의-로그) `asst.log`에서 확인할 수 있습니다.

## MaaCore 또는 리소스 다운로드 실패

[다운로드가 느린 경우](cli-config.md#다운로드가-느린-경우)를 참고하세요.

## macOS에서 `~/.config/maa`를 설정 디렉터리로 사용

macOS에서는 기본적으로 `~/Library/Application Support/com.loong.maa/config`를 사용합니다. 환경 변수 `XDG_CONFIG_HOME`을 설정하면 그 안의 `maa` 디렉터리를 사용합니다:

```bash
export XDG_CONFIG_HOME="$HOME/.config"
```

심볼릭 링크를 만들 수도 있으며, 이때는 환경 변수를 설정할 필요가 없습니다. 기본 설정 디렉터리가 이미 있으면 먼저 `~/.config/maa`로 옮기세요:

```bash
mkdir -p "$HOME/.config/maa" "$(dirname "$(maa dir config)")"
ln -s "$HOME/.config/maa" "$(maa dir config)"
```

## 문제 신고 방법

[GitHub][issues]에 issue를 작성하고 `maa version`의 출력, 사용한 설정 파일, `-vv`를 추가하여 실행한 로그, [MaaCore의 로그](usage.md#maacore의-로그)를 첨부하세요.

제출하기 전에 개인 정보를 삭제하세요. 설정 파일에는 계정, 보고용 ID, MirrorChyan의 CDK가 있을 수 있으며, MaaCore의 로그에도 계정과 보고용 ID가 기록됩니다.

인식 오류나 게임 업데이트 후 작업이 멈추는 문제는 보통 MaaCore에서 발생합니다. [MAA 저장소][maa-issues]에 신고하세요.

[emulator-ports]: https://maa.plus/docs/ko-kr/manual/connection.html#포트-번호-입력
[issues]: https://github.com/MaaAssistantArknights/maa-cli/issues
[maa-issues]: https://github.com/MaaAssistantArknights/MaaAssistantArknights/issues
