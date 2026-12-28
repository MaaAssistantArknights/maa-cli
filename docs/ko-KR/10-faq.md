# 자주 묻는 질문

## 기기에 연결할 수 없을 때

먼저 기기가 연결되어 있고 게임이 실행 중인지 확인하세요. `maa startup`을 제외한 기본 작업은 에뮬레이터와 게임을 자동으로 시작하지 않습니다. `maa startup`으로도 연결되지 않는다면 프로필의 `[device]` 아래 `type`이 [실제 기기](04-devices.md)와 일치하는지 확인하세요.

이어서 사용하는 연결 방식에 해당하는 항목만 확인하세요.

- **ADB**: `adb devices`를 실행하세요. 목록에 기기가 표시되고 상태가 `device`여야 합니다. 네트워크로 연결하는 기기가 목록에 없다면 먼저 `adb connect <주소>`를 실행하세요. `address`를 지정했다면 [에뮬레이터 포트][emulator-ports]를 확인하세요. 여러 인스턴스를 사용할 때는 인스턴스마다 포트가 다릅니다.
- **PlayCover**: PlayCover에서 MaaTools를 켜세요. `address`의 포트가 게임 창 제목 표시줄에 표시된 포트와 일치하는지 확인하세요.

로그에 `UnsupportedResolution`이 표시되면 게임 화면의 가로세로 비율을 16:9로, 해상도를 1280 × 720 이상으로 설정하세요.

그래도 연결되지 않으면 `maa startup -vv`처럼 기존 명령 끝에 `-vv`를 추가해 다시 실행하고 [MaaCore 로그](05-commands.md#maacore-로그)를 확인하세요.

## There is no profile `default`

프로필을 지정하지 않으면 maa-cli는 `default`라는 설정을 찾습니다. 처음 사용한다면 먼저 [프로필을 만드세요](02-quickstart.md#프로필-만들기).

다른 이름으로 프로필을 만들었다면 `-p`로 이름을 지정하세요. 다음은 `profiles/phone.toml`로 게임을 실행하는 예입니다.

```bash
maa startup -p phone
```

## uses config v1, but config v2 is required

`maa fight` 등 기본 작업에는 v2 프로필이 필요합니다. maa-cli는 버전 번호가 없는 설정 파일을 v1으로 읽습니다.

- 0.7 설정을 계속 사용하고 있다면 [v2로 변환](09-migration.md#v1-설정-변환)하세요. 버전 번호만 바꿔서는 안 됩니다.
- 이미 v2 형식으로 작성했다면 버전 번호가 빠지지 않았는지 확인하세요. TOML 파일은 첫 테이블 헤더 앞에 `version = 2`를 명시해야 합니다.

## has no effect any more, please remove it

0.8부터는 `overlays/`의 기본 작업 매개변수를 읽지 않습니다. 이성 회복제 사용 한도 등의 설정이 적용되지 않은 채 작업이 실행되는 것을 막기 위해 maa-cli는 해당 이전 파일을 발견하면 오류를 표시하고 중지합니다.

유지할 매개변수를 먼저 명령줄이나 [사용자 지정 작업](06-tasks.md)에 옮긴 뒤 오류 메시지에 나온 파일을 다른 곳으로 이동하세요.

## the activities of the game are unknown

작업에서 `on_side_story`로 이벤트 진행 여부를 확인하려 하지만 아직 로컬에 이벤트 정보가 없습니다. 일반 실행 시에는 자동으로 다운로드하지만 `--dry-run`으로 미리 볼 때는 다운로드하지 않습니다.

먼저 이벤트 정보를 업데이트한 뒤 다시 미리 보세요.

```bash
maa hot-update
```

## 작업 진행 상황이 보이지 않을 때

기본적으로 작업 진행 상황은 터미널에 표시됩니다. 작업을 시작할 때 사용한 옵션에 따라 출력 위치를 확인하세요.

| 실행 시 설정 | 진행 상황 확인 방법 |
| --- | --- |
| `-d` | 백그라운드에서 실행 중입니다. `maa watch`로 확인하세요. 작업이 여러 개면 `maa ps`로 번호를 찾고 `maa watch <번호>`를 실행하세요. |
| `--log-file` | 지정한 로그 파일을 확인하세요. 파일 이름을 지정하지 않았다면 `maa dir log`로 [로그 디렉터리](05-commands.md#로그)를 찾으세요. |
| `-q` 사용 또는 `MAA_LOG`를 `Warn`, `Error`로 설정 | 진행 정보가 필터링됩니다. 다음에 실행할 때 `-q`를 빼거나 `MAA_LOG` 설정을 해제하세요. |

## MaaCore 또는 리소스 다운로드 실패

로그에 GitHub에 연결할 수 없다고 표시되면 [프록시를 설정하거나 다운로드 출처를 변경](08-update.md#다운로드-속도가-느릴-때)한 뒤 기존 명령을 다시 실행하세요.

## macOS에서 `~/.config/maa`를 설정 디렉터리로 사용하기

macOS 기본 설정 디렉터리는 `~/Library/Application Support/com.loong.maa/config`입니다. 기존 설정이 있으면 먼저 원래 디렉터리의 파일을 `~/.config/maa`로 옮기고 다음 중 한 가지 방법을 선택하세요.

**maa-cli의 설정 디렉터리만 변경**하려면 `MAA_CONFIG_DIR`을 설정하세요.

```bash
export MAA_CONFIG_DIR="$HOME/.config/maa"
```

**XDG 규약을 따르는 프로그램이 `~/.config`를 함께 사용**하도록 하려면 `XDG_CONFIG_HOME`을 설정하세요. maa-cli는 이 디렉터리 아래의 `maa` 하위 디렉터리를 찾습니다.

```bash
export XDG_CONFIG_HOME="$HOME/.config"
```

**환경 변수를 변경하지 않으려면** 기본 디렉터리가 `~/.config/maa`를 가리키도록 심볼릭 링크를 만드세요. 먼저 `maa dir config`로 현재 기본 경로를 사용 중인지 확인하세요. 해당 경로에 디렉터리가 이미 있다면 그 안에 같은 이름의 링크가 생성되지 않도록 먼저 다른 곳으로 옮기세요.

```bash
mkdir -p "$HOME/.config/maa" "$(dirname "$(maa dir config)")"
ln -s "$HOME/.config/maa" "$(maa dir config)"
```

## 문제 제보

- 게임 화면 인식 오류, 게임 업데이트 후 작업이 멈추는 현상 등은 [MAA 저장소][maa-issues]에 제보하세요.
- 명령, 설정, 설치, 업데이트 관련 문제는 [maa-cli 저장소][issues]에 제보하세요.

실행한 명령, 예상한 결과, 실제 결과를 설명하고 `maa version` 출력, 관련 프로필과 작업 파일, `-vv`를 추가해 실행한 로그를 첨부하세요. 게임 조작과 관련된 문제라면 [MaaCore 로그](05-commands.md#maacore-로그)도 함께 첨부하세요.

**게시하기 전에 설정과 로그에서 계정 이름, 데이터 전송용 ID, MirrorChyan CDK를 삭제하세요.**

[emulator-ports]: https://maa.plus/docs/ko-kr/manual/connection.html#에뮬레이터-관련-문서-및-참조-포트
[issues]: https://github.com/MaaAssistantArknights/maa-cli/issues
[maa-issues]: https://github.com/MaaAssistantArknights/MaaAssistantArknights/issues
