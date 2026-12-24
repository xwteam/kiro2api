<div align="center">

<img src="../logo.png" width="128" height="128" alt="kiro2api">

<h1>kiro2api</h1>
<h3>다중 프로토콜 AI 중계 · Kiro 백엔드</h3>
<p>단일 코드베이스로 OpenAI / Anthropic / OpenAI-Responses / Gemini 4대 주류 AI SDK 호환, Kiro(CodeWhisperer) 백엔드가 Claude 계열 모델을 통합 제공, 순수 비동기 Rust 아키텍처, Docker 빠른 배포.</p>

<p>
  <img src="https://img.shields.io/badge/Rust-2024-orange?style=flat-square&logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/axum-0.8-000000?style=flat-square&logo=rust&logoColor=white" alt="axum">
  <img src="https://img.shields.io/badge/tokio-async-4E9A06?style=flat-square&logo=rust&logoColor=white" alt="tokio">
  <img src="https://img.shields.io/badge/Docker-20.10+-2496ED?style=flat-square&logo=docker&logoColor=white" alt="Docker">
  <img src="https://img.shields.io/badge/arch-amd64%20%7C%20arm64-4285F4?style=flat-square&logo=linux&logoColor=white" alt="Arch">
  <img src="https://img.shields.io/badge/License-MIT-green?style=flat-square" alt="License">
  <img src="https://img.shields.io/badge/version-v0.23.3-success?style=flat-square" alt="Version">
</p>

<p>
  <a href="#-최근-업데이트">최근 업데이트</a> &bull;
  <a href="#-핵심-기능">핵심 기능</a> &bull;
  <a href="#-시스템-요구사항">시스템 요구사항</a> &bull;
  <a href="#-빠른-배포">빠른 배포</a> &bull;
  <a href="#-통합-예제">통합 예제</a> &bull;
  <a href="#-api-엔드포인트">API 엔드포인트</a> &bull;
  <a href="#-설정">설정</a> &bull;
  <a href="#-주의사항">주의사항</a> &bull;
  <a href="#-로드맵">로드맵</a>
</p>

<p>
  📖 문서 언어: <a href="../zh-CN/README.md">简体中文</a> | <a href="../zh-TW/README.md">繁體中文</a> | <a href="../en/README.md">English</a> | <a href="../ja/README.md">日本語</a> | 한국어
</p>

<br>

<a href="https://github.com/xwteam/kiro2api/issues"><img src="https://img.shields.io/github/issues/xwteam/kiro2api?style=flat-square" alt="Issues"></a>
<a href="https://github.com/xwteam/kiro2api/stargazers"><img src="https://img.shields.io/github/stars/xwteam/kiro2api?style=flat-square" alt="Stars"></a>

</div>

---

> [!NOTE]
> 이 프로젝트는 연구 및 학습 목적으로만 사용됩니다. 책임감 있게 사용하고 상업적 목적으로 사용하지 마십시오.

> [!IMPORTANT]
> `apiKey`/`API_KEY`가 비어 있으면 프로토콜 엔드포인트가 **개방 액세스** 상태가 됩니다(시작 시 경고 표시). 외부 배포 시 반드시 설정하십시오. 관리 인터페이스 `/api/admin/*`는 `adminApiKey`(미설정 시 `apiKey`로 폴백)를 설정한 뒤에야 보호됩니다 — **두 key를 모두 설정하지 않으면 관리 인터페이스도 패널과 똑같이 개방 상태**가 되어, 누구나 자격 증명을 추가·삭제하고 인증 키를 바꿀 수 있습니다. `/admin`, `/user` 패널 본체는 언제나 인증이 걸려 있지 않습니다. 공개 인터넷에 배포한다면 `ADMIN_API_KEY`를 반드시 설정하십시오. 컨테이너 이미지는 `HOST=0.0.0.0`이 기본 내장되어 있습니다. 베어메탈 배포 시에는 `HOST`를 함부로 `0.0.0.0`으로 바꾸지 마십시오.

> [!TIP]
> 백엔드는 Kiro(CodeWhisperer) 계정 풀입니다. **사용 가능한 모델은 계정 구독 등급에 따라 결정됩니다**: 무료 등급(KIRO FREE)은 일반적으로 `claude-sonnet-4.5`만 허용하며, opus/GPT 등은 더 높은 등급이 필요합니다 — 지원되지 않는 모델을 요청하면 조용히 실패하는 대신 400(`INVALID_MODEL_ID`)을 명확히 반환합니다.

---

## 📝 최근 업데이트

> 아래 표에는 **최근 10건**만 있습니다. 전체 변경 로그는 [CHANGELOG.md](../../CHANGELOG.md)를 참조하세요.

| 날짜 | 업데이트 내용 |
|------|----------|
| 2026-12-24 | v0.23.3 - 🛠️ **작은 문제 일괄 수정**. 스로틀 로그에 업스트림 429가 빠짐없이 기록됩니다. 한도가 소진된 계정이 재시작 후 정상 상태로 잘못 표시되던 문제를 수정했습니다. 일괄 가져오기가 지정한 우선순위와 가중치를 사용합니다. 웹 검색이 스트리밍을 지원합니다. 이미 있는 계정을 추가하면 저장되지 않았음을 알립니다. 프록시 인증 정보만 따로 지울 수 있습니다. 사용량 창이 화면 언어를 따릅니다. |
| 2026-12-24 | v0.23.2 - 🛠️ **계정 편집에서 프록시 변경이 저장되지 않던 문제 수정**. 변경 사항이 저장되고 새 요청부터 바로 적용됩니다. 편집 창에서 현재 프록시를 확인하고 해제할 수 있으며, 사용할 수 없는 프록시 URL은 저장 성공으로 표시하지 않고 오류를 반환합니다. |
| 2026-12-24 | v0.23.1 - 🛠️ **관리 패널의 Gemini 통합 예제 수정**. 기존 예제를 그대로 복사하면 404가 반환되었습니다. 이제 base URL은 포트까지만 쓰고 API 버전은 `v1beta`로 따로 지정합니다. 소스 주석도 정리했으며, 그 외 동작은 변경 없음. |
| 2026-12-12 | v0.23.0 - 🎯 **기본 Kiro CLI 버전을 3.10.2로 업데이트**. 기본 `kiroCliVersion` `3.3.0` → `3.10.2`, 그 외 동작은 변경 없음. 대화/모델 목록/잔액/웹 검색 모두 정상 동작을 확인했습니다. CLI 엔드포인트는 계속 선택 사항이며 기본은 여전히 ide-runtime. |
| 2026-12-12 | v0.22.0 - 🎯 **기본 Kiro IDE 버전을 1.7.25로 업데이트**. 기본 `kiroVersion` `1.4.178` → `1.7.25`, 내장 agent 런타임(KAS) `0.66.102-hotfix.1` → `0.66.164`, 그 외 동작은 변경 없음. 대화/모델 목록/잔액/웹 검색 모두 정상 동작을 확인했습니다. |
| 2026-11-15 | v0.21.0 - 🎯 **「IDE 새 주소」 엔드포인트 추가, 기본값으로 설정**. 업스트림의 이전 호스트가 중단되어 이제 새 서비스 `runtime`/`management.kiro.dev`를 사용합니다. `upstreamEndpoint`는 `ide`(이전 호스트, 폴백)/`ide-runtime`(기본)/`cli`. 대화/모델 목록/잔액/웹 검색 모두 정상 동작을 확인했으며, 명시 설정이 없는 배포는 업그레이드 시 중단된 이전 호스트에서 자동 전환됩니다. |
| 2026-11-15 | v0.20.0 - 🛠️ **기존 클라이언트 버전이 업스트림에서 중단되어 이번 버전으로 반드시 업그레이드해야 합니다**. ① IDE 기본 버전은 1.4.178입니다. `kiroVersion`을 `0.11.107`로 명시했다면 수정하거나 삭제하세요. ② `profileArn`을 자동 보완·저장합니다. 버전 중단이나 profile 설정 오류로 계정에 불이익을 주지 않으며, profile에 문제가 있는 계정은 다음 계정으로 재시도합니다. ③ 선택적인 CLI 엔드포인트와 공식 버전 확인 및 클라이언트 식별 설정을 추가했으며 재시작 후 적용됩니다. |
| 2026-11-06 | v0.19.0 - 🛠️ **스트리밍 계정 상태와 사용량 기록을 수정하고 시작 시 계정 전환을 통일했습니다**. ① 정상 종료될 때만 성공으로 기록하고 중간 오류는 실패로, 클라이언트 연결 종료는 계정 상태에 반영하지 않습니다. ② 사전 읽기는 실제 내용을 기다리며 계량 후 오류나 프레임 중간 연결 종료에도 계정을 전환하고, 모든 계정이 시작 시 거부하면 비 200을 반환합니다. ③ 출력과 업스트림 계량이 없는 실패는 기록하지 않고 소비가 있는 실패는 `failed: true`, 소비가 있는 클라이언트 연결 종료 기록은 `false`로 표시하며 집계는 실패 상태에 따라 중복을 제거합니다. |
| 2026-11-06 | v0.18.1 - 🛠️ **일반 오류 이벤트를 성공으로 처리하지 않고 계정 토큰 저장을 수정했습니다**. ① 업스트림 오류 이벤트를 예외 프레임과 동일하게 처리해 네 프로토콜에서 오류를 반환하고 스로틀 신호를 계정 풀에 전달합니다. ② IAM Identity Center / Builder ID 로그인과 갱신 시 `accessToken`을 저장합니다. 기존 자격 증명은 마이그레이션 없이 다음 갱신 때 자동으로 수정됩니다. |
| 2026-11-06 | v0.18.0 - 🛡️ **업스트림의 응답 거부를 빈 정상 응답으로 처리하지 않습니다**. 네 프로토콜 모두 스트리밍과 비스트리밍에서 각자의 거부 종료 표시를 반환하고 이미 출력된 본문은 보존합니다. 클라이언트는 종료 이유를 확인하고 거부된 턴의 도구 호출을 실행하지 않아야 합니다. |
| 2026-08-19 | v0.17.2 - 📄 **문서만 수정. 코드는 v0.17.1과 완전히 동일하며 재배포가 필요 없습니다**. ①다국어 README 갱신 이력 중 9행이 잘못된 언어였습니다(번체에 간체, 일본어와 한국어에 영어). 두 가지 문안을 여섯 파일에 돌려 쓰고 언어별로 작성하지 않은 것이 원인입니다. 현재 60행 전체를 한 줄씩 확인했습니다. ②5개 API.md에 버전 계약이 빠져 있었습니다 — v0.15.0은 일본어·한국어·번체 세 곳에 아예 없었고, 그 버전이 바로 서버 내장 검색이 실제로 연결된 버전(`server_tool_use` / `web_search_tool_result` 추가)이라 이 세 언어 독자는 전혀 볼 수 없었습니다. v0.16.0은 다섯 곳 모두 누락. 현재는 모두 갖춰졌습니다. ③v0.17 계약 문안을 추가하고 남은 옛 버전 번호를 정리했습니다 |
| 2026-08-11 | v0.17.1 - 🩹 **v0.17.0에서 들어온 회귀 수정**: 세 프로토콜(OpenAI/Gemini/Responses)의 스트리밍 출구가 **응답 끝부분을 삼킬** 수 있었습니다. 지난 버전에서 thinking 분리를 연결할 때 스플리터의 "투입"만 연결하고 "스트림 종료 시 비우기"를 연결하지 않았습니다 — 스플리터는 청크에 걸쳐 잘린 `<thinking`을 잡기 위해 마지막 몇 바이트를 보류하고 종료 시 flush로 내보냅니다. 이것이 없으면 응답 끝에 `<` 하나만 나와도(코드의 `<div`, `<Component`는 매우 흔함) 그 부분이 영영 사라집니다. 네이티브 Anthropic 출구는 처음부터 정상이었고, 이번에 새로 연결한 셋에서 누락되었습니다 |
| 2026-08-10 | v0.17.0 - 🎯 **지난 모든 수정에 같은 질문을: 정말 모든 호출 지점에 도달했는가?** 공용 함수를 고쳐도 어떤 호출부는 그대로거나, 같은 이름의 비공개 함수가 공용 구현을 가려 전체 검색에서는 "통일됨"처럼 보인다. 이번에 26곳을 찾아 고쳤고, 재점검에서 절반만 된 6곳이 더 나와 함께 처리했다. 주요 항목: ①**200이어도 이벤트 스트림에 exception이 있으면 성공으로 기록** — 200을 받는 순간 성패가 확정되어 불량 계정은 결코 강등되지 않고 재시도도 없음; ②**구 활성화/비활성화 API는 저장하지 않고, 정상 종료(docker stop)는 풀을 전혀 플러시하지 않음** — 컨테이너가 재시작될 때마다 한도/정지/machineId 판정을 잊고 사용자 한도로 다시 학습; ③토큰 연장이 별도의 가용성 판정을 써서 "한도 소진" 단계가 빠져, 이미 거부된 계정을 계속 갱신; ④**축약된 도구 이름 복원이 4개 스트리밍 출구 중 1개에만 있어**, 나머지 3개 프로토콜은 클라이언트가 선언하지 않은 도구 이름을 받음. 추가: OpenAI/Gemini/Responses의 extended thinking(응답 측 thinking 분리도 함께 — 켜기만 하고 분리하지 않으면 본문에 섞여 더 나쁨), 이 셋에 세션 식별자, Gemini 스트림 SSE 킵얼라이브, CORS, `KIRO_API_KEY` 환경 변수 |
| 2026-08-10 | v0.16.0 - 🔍 **독립 재점검을 한 번 더 돌려 6곳을 발견 — 그중 몇 곳은 과거 수정이 절반만 반영된 것**. ①요청 번호 형식 수정이 **5개 호출 지점 중 3곳에만 반영**: balance와 models_cache가 같은 이름의 옛 생성기를 각자 비공개로 두어 공용 구현을 가렸고, 전체 검색에서는 "통일됨"처럼 보였습니다; ②**로그인 흐름에 요청 헤더가 빠져 있었고** 갱신 체인과도 통일되지 않았으며, 이제 같은 구현을 함께 사용합니다; ③**region을 세 체인이 각자 계산**(데이터 플레인은 profileArn, 잔액/모델은 맨 cred.region) → 잔액을 영영 조회 못 함; ④history의 도구 이름이 축약을 거치지 않아 tools 목록의 축약명과 불일치; ⑤**우선순위를 바꿔도 재선택이 일어나지 않음**(스티키에서는 바꾼 의미가 없음); ⑥**전체 풀 정지 후 자가 복구가 없음** — 상류가 잠시 흔들려 전부 정지되면 누군가 재시작할 때까지 풀은 완전히 사용 불능. 그 외: README 갱신 이력은 최근 10건만, 전체는 CHANGELOG 참조 |
| 2026-08-10 | v0.15.0 - 🔁 **한도가 소진된 계정을 재시작할 때마다 다시 학습하지 않습니다**(사용자가 직접 물었습니다: "한도를 다 쓴 계정은 이미 비활성화된 것 아닌가요? 왜 비활성 계정으로 요청이 가죠?"). 비활성화는 되어 있었지만 **메모리에만** 있었습니다 — 이전에 한 번의 흔들림으로 계정을 영구히 죽이지 않으려고 런타임 정지는 저장하지 않기로 했는데, 한도 소진은 바로 **명확한 복구 시각이 있는** 종류였습니다. 그래서 릴리스마다 재시작하며 "누가 한도 소진인지"를 잊고 **사용자의 요청**으로 다시 발견했습니다(실측: 처음 2번이 502, 3번째에야 성공) → 이제 복구 시각과 함께 저장하여 재시작 후에도 기억하고, 시각이 되면 자동으로 풀에 복귀합니다. 복구 시각은 상류의 `nextResetAt`을 우선하고 없으면 다음 달 1일로 추정합니다. 그 외: **서버 내장 검색 `web_search`가 실제로 연결되었습니다** — 이전에는 이 도구 선언을 "허용"만 했을 뿐(400을 내지 않음) 실제로 검색하지 않았고, 모델이 평범한 문장을 돌려주면 클라이언트는 검색했다고 믿었습니다. 이제 이런 요청은 데이터 플레인에 들어가기 전에 가로채 상류 `/mcp` 결과로 `server_tool_use` + `web_search_tool_result`를 합성합니다 |

---

## 🌟 핵심 기능

> 📖 자세한 사용 문서: [USAGE.md](USAGE.md)

### 🔌 4개 프로토콜 프런트엔드, 하나의 백엔드

- 하나의 서비스로 **OpenAI Chat**, **Anthropic Messages**, **OpenAI Responses**, **Gemini 네이티브** 네 가지 SDK 형식 동시 제공
- 내부적으로 **Anthropic Messages를 중추 모(母) 포맷**으로 삼고, 나머지 프로토콜은 양방향 변환 후 동일한 중계 코어를 재사용
- 각 프로토콜 모두 **스트리밍(SSE)**, **함수 호출(도구) 실전달**, **이미지 입력(멀티모달)** 지원
- **이중 프리픽스 마운트**: 각 프로토콜을 표준 베어 프리픽스와 명시적 벤더 프리픽스(`/openai/v1`, `/claude/v1`, `/gemini/v1beta`)에 동시 마운트하여, 주요 SDK가 `base_url`만 채우면 바로 사용 가능

### 🔐 통합 인증 게이트

- 키 추출 채널은 6개이며 `Authorization: Bearer` > `x-api-key` > `x-goog-api-key` > 쿼리(`?api_key=` > `?token=` > `?key=`) 순으로 모두 받습니다. 값은 상수 시간 비교, 실패 시 즉시 `401`
- `adminApiKey`(미설정 시 `apiKey`로 폴백)로 `/api/admin/*` 보호, 둘 다 설정되지 않으면 이 게이트는 개방 모드; 보유자는 자신의 **API-KEY**로 `/api/user/*` 액세스
- `/health`, `/v1/ping` 등 헬스 엔드포인트는 인증 불필요

### 🔄 계정 풀 및 토큰 자가 치유

- **다중 계정 스케줄링**: `priority`(기본값, 현재 계정을 계속 사용하고 사용할 수 없게 되면 우선순위 숫자가 작은 계정으로 전환)와 `balanced`(`weight` 가중 라운드로빈) 두 가지 전략, 관리 패널에서 런타임 전환 가능
- 계정별 독립 RPM 제한; 실패는 유형별(영구 무효 / 모호한 인증 / 한도 소진 / 일시적)로 나누어 처리
- 토큰 만료 시 **메모리 내 자동 갱신**(싱글플라이트 조율로 동시 갱신에 따른 연쇄 401 방지), 갱신 성공 시 `credentials.json`에 원자적 저장
- Builder ID 디바이스 코드 / IAM SSO 인가 코드 / 소셜 토큰 세 가지 로그인 플로우 지원, 기존 Kiro 자격 증명을 그대로 drop-in 가능

### 🔀 실패 시 재시도

- `429`, `5xx`, 네트워크 오류가 발생하면 백오프 후 다른 계정으로 재시도하며, 한 요청에서 최대 3개 계정까지 시도합니다
- 한도가 소진되었거나 요청한 모델을 지원하지 않는 계정은 바로 다른 계정으로 바꾸며, 이 횟수에 포함하지 않습니다. 요청 자체의 오류는 재시도하지 않고 계정에도 영향을 주지 않으며, 원인을 그대로 클라이언트에 반환합니다
- body-aware 실패 분류: 진짜 자격 증명 무효만 영구 비활성화합니다. 스로틀 같은 일시적 실패는 쿨다운 후 자동으로 복구되고, 한도가 소진되었거나 업스트림이 정지한 계정은 사용이 중지됩니다

### 🖥 웹 관리 패널

- 내장 정적 관리 콘솔(`/admin`), `adminApiKey`로 로그인, 풍부한 `/api/admin/*` 인터페이스로 구동
- **대시보드**: 가동 시간 실시간 카운터, 전역 잔여 크레딧, 시스템 정보(버전/Rust/OS/메모리/CPU/PID/실행 모드), 후원 QR 코드 카드(원격 설정 실시간 로드), **업데이트 확인**(GitHub Release 비교, 대화상자에서 현지화된 릴리스 노트 + 업그레이드 명령 표시)
- **계정 관리**: 추가/삭제/수정/조회, 3가지 대화형 로그인, 일괄 가져오기(항목별 생존 검증 + 중복 제거), 우선순위/가중치, 잔액 조회
- **API-KEY 관리**: 발급/비활성화/라벨 수정, key별 사용량 및 페이지 단위 기록
- **모델 테스트**: 패널에서 임의의 모델에 테스트 요청을 보내 연결성 확인; 커스텀 key가 없으면 마스터 API 키로 폴백
- **사용량 통계**: 일별/계정별 차원, 클라이언트 IP 및 계정 라벨 포함, 일별 드릴다운
- **실시간 로그**: 구조화 테이블 + 방향 필터 + 검색 + 페이지네이션 + SSE 실시간 푸시 + 다운로드
- **설정**: 런타임에 부하 분산/인증 키 변경, 통합 예시(프로토콜×언어 복사 가능 스니펫), **원클릭 서비스 재시작**
- 상단 컨트롤 바: 실행 상태 배지, GitHub, 재시작, 다크/라이트 테마, 5개 언어 전환

### 👤 사용자 패널

- 내장 사용자 콘솔(`/user`), 보유자가 자신의 **API-KEY**로 로그인(관리자 권한 불필요)
- 해당 key의 할당량, 누적 사용량, 페이지 단위 기록 확인, `/api/user/*`로 구동

### 🧭 모델 이름 매핑

- 클라이언트가 전달한 모델 이름을 **소문자 부분 문자열** 기준으로 Kiro 내부 모델에 매칭(미매칭 시 → `400`)
- 세 프로토콜의 `/models`는 같은 **내장 카탈로그**(현재 18종, 순서도 동일)를 반환하며, 계정 풀을 읽지 않고 구독 등급으로 필터링하지도 않습니다 — 목록에 있어도 등급 미인가면 `400`이 날 수 있고, 목록에 없어도 이름 매핑만 되면 동작합니다. 계정들의 업스트림 모델 합집합(비어 있으면 이 카탈로그)은 `GET /api/admin/models` 참고

### ⚡ 고성능 아키텍처

- **Rust + axum 0.8 + tokio** 기반, 전체 체인 비동기 논블로킹
- AWS eventstream 프레임 디코딩, 계정 풀 직렬 락 점유의 임계 구역 최소화, 네트워크 발송 즉시 해제
- 강력한 타입 serde 검증, 각 프로토콜별 독립 어댑터 모듈
- 멀티스테이지 Docker 빌드, non-root 실행(gosu), 멀티 아키텍처 이미지, 헬스체크

---

## 📋 시스템 요구사항

| 종속성 | 버전 | 설명 |
|------|------|------|
| Rust | 2024 edition | 소스에서 빌드할 때만 필요; Docker 배포는 로컬 설치 불필요 |
| Docker | 20.10+ | Docker 배포 권장 |
| Kiro 계정 | — | 유효한 Kiro(CodeWhisperer) 자격 증명 필요(Builder ID / IdC / 소셜 로그인) |
| 아키텍처 | amd64 / arm64 | 공식 이미지 멀티 아키텍처, 둘 중 자동 매칭 |

> [!TIP]
> Docker 배포를 사용하면 로컬에 Rust 환경을 설치할 필요가 없으며, Docker와 유효한 Kiro 자격 증명만 있으면 됩니다.

---

## ⚡ 빠른 배포

> 📖 자세한 배포 문서: [DEPLOY.md](DEPLOY.md)

> **전제 조건**: 유효한 Kiro(CodeWhisperer) 계정 자격 증명이 필요합니다.

### 1. Kiro 자격 증명 획득

Kiro 클라이언트 / 기존 Kiro 자격 증명에서 다음 필드를 내보내거나, 관리 패널의 3가지 대화형 로그인(Builder ID 디바이스 코드 / IAM SSO 인가 코드 / 소셜 토큰)으로 현장에서 획득하십시오:

| 필드 | 설명 |
|------|------|
| `accessToken` / `refreshToken` | 액세스 토큰과 리프레시 토큰(만료 시 자동 갱신) |
| `expiresAt` | 토큰 만료 시각(RFC3339) |
| `authMethod` | `social`(`profileArn` 포함) 또는 `idc`(`clientId`/`clientSecret` 포함) |

### 2. Docker 배포

```bash
# 저장소 복제
git clone https://github.com/xwteam/kiro2api.git
cd kiro2api

# 환경 변수 파일 생성
cp .env.example .env
```

`.env`를 편집하여 최소한 외부 호출 키 `API_KEY` 하나를 입력하십시오:

```env
API_KEY=sk-당신의외부호출키
# 관리자 전용 독립 키. 공개 인터넷 배포 시 필수(설정하지 않으면 /api/admin/*가 API_KEY로 폴백되며, 둘 다 없으면 개방 상태).
# 필요 없다면 줄 전체를 주석 처리하십시오 — 빈 값으로 쓰면 config.json에 설정해 둔 키를 덮어씁니다.
ADMIN_API_KEY=sk-당신의관리자키
```

Kiro 계정 자격 증명을 `data/credentials.json`(배열, 기존 Kiro 자격 증명을 그대로 drop-in 가능)에 배치하십시오:

```json
[
  {
    "id": 12345,
    "accessToken": "...",
    "refreshToken": "...",
    "expiresAt": "2026-07-25T12:00:00Z",
    "authMethod": "social",
    "profileArn": "arn:aws:codewhisperer:us-east-1:...:profile/...",
    "machineId": "..."
  }
]
```

서비스 시작:

```bash
mkdir -p data
docker compose up -d
```

로그를 확인하여 시작 성공 확인:

```bash
docker compose logs -f
# 계정 풀 준비 완료 및 리스닝 포트가 표시되면 시작 성공
```

### 3. 검증

```bash
# 헬스 체크
curl http://localhost:8080/health
# {"service":"kiro2api","status":"ok","version":"0.23.3"}

# 내장 모델 카탈로그 조회
curl http://localhost:8080/v1/models \
  -H "Authorization: Bearer sk-당신의API키"

# 테스트 요청 보내기
curl -X POST http://localhost:8080/v1/chat/completions \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-당신의API키" \
  -d '{"model":"claude-sonnet-4.5","messages":[{"role":"user","content":"안녕하세요"}]}'
```

AI 응답 텍스트가 표시되면 배포 성공입니다. 401이 반환되면 API Key가 올바른지 확인하십시오.

---

## 🧪 통합 예제

> [!NOTE]
> 모든 API 요청에는 API Key가 필요합니다. 게이트는 아래 채널을 이 우선순위로 모두 받아들이므로, 어느 것을 써도 됩니다:
> - `Authorization: Bearer sk-xxx`(권장, OpenAI/Anthropic SDK 호환)
> - `x-api-key: sk-xxx`
> - `x-goog-api-key: sk-xxx`(공식 `google-genai` SDK가 기본으로 쓰는 채널)
> - 쿼리 파라미터 `?api_key=sk-xxx` / `?token=sk-xxx` / `?key=sk-xxx`(헤더를 설정할 수 없는 브라우저 SSE, Gemini 생태 표준)
>
> base URL은 **표준 베어 프리픽스**를 사용합니다: OpenAI = `{host}/v1`, Anthropic = `{host}`(SDK가 자동으로 `/v1/messages` 보완), Gemini = `{host}`(API 버전을 `v1beta`로 지정, 아래 예시 참고). 명시적 벤더 프리픽스 `/openai/v1`, `/claude/v1`, `/gemini/v1beta`도 사용 가능합니다.

<details>
<summary><b>OpenAI SDK (Python)</b></summary>

```python
from openai import OpenAI

client = OpenAI(
    base_url="http://localhost:8080/v1",
    api_key="sk-당신의API키",
)

resp = client.chat.completions.create(
    model="claude-sonnet-4.5",
    messages=[{"role": "user", "content": "Hello"}],
)
print(resp.choices[0].message.content)
```

</details>

<details>
<summary><b>Anthropic SDK (Python)</b></summary>

```python
import anthropic

client = anthropic.Anthropic(
    base_url="http://localhost:8080",
    api_key="sk-당신의API키",
)

msg = client.messages.create(
    model="claude-sonnet-4.5",
    max_tokens=1024,
    messages=[{"role": "user", "content": "Hello"}],
)
print(msg.content[0].text)
```

</details>

<details>
<summary><b>Gemini SDK (Python)</b></summary>

```python
from google import genai

client = genai.Client(
    api_key="sk-당신의API키",
    http_options={"base_url": "http://localhost:8080", "api_version": "v1beta"},
)

resp = client.models.generate_content(
    model="claude-sonnet-4.5",
    contents="Hello",
)
print(resp.text)
```

</details>

<details>
<summary><b>cURL</b></summary>

```bash
# 비스트리밍 요청
curl -X POST http://localhost:8080/v1/chat/completions \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-당신의API키" \
  -d '{"model":"claude-sonnet-4.5","messages":[{"role":"user","content":"Hi"}]}'

# 스트리밍 요청
curl -X POST http://localhost:8080/v1/chat/completions \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-당신의API키" \
  -d '{"model":"claude-sonnet-4.5","messages":[{"role":"user","content":"Hi"}],"stream":true}'
```

</details>

<details>
<summary><b>함수 호출(도구)</b></summary>

```python
resp = client.chat.completions.create(
    model="claude-sonnet-4.5",
    messages=[{"role": "user", "content": "서울 오늘 날씨 어때"}],
    tools=[{
        "type": "function",
        "function": {
            "name": "get_weather",
            "description": "지정한 도시의 날씨 조회",
            "parameters": {
                "type": "object",
                "properties": {"city": {"type": "string"}},
                "required": ["city"]
            }
        }
    }]
)
```

> 도구 호출은 네 가지 프로토콜 간에 **실전달**됩니다(Anthropic `tool_use` / OpenAI `tool_calls` / Gemini `functionCall`), 시뮬레이션하지 않습니다.

</details>

---

## 📡 API 엔드포인트

> 📖 자세한 API 문서: [API.md](API.md)

<details>
<summary><b>클릭하여 전체 엔드포인트 목록 펼치기</b></summary>

> **이중 프리픽스 공존**: 각 프로토콜은 「표준 베어 경로」와 「명시적 벤더 프리픽스 경로」를 동시에 제공합니다. 베어 경로는 공식 SDK가 `base_url`을 채울 때 접미사를 붙이지 않아도 바로 사용 가능하며, 벤더 프리픽스는 4개 벤더를 명확히 구분하는 데 사용됩니다.

### OpenAI 호환 (`/v1` 또는 `/openai/v1`)

| 메서드 | 엔드포인트 | 기능 |
|------|------|------|
| GET | `/models` | 모델 목록(내장 카탈로그, 구독 등급으로 필터링되지 않음) |
| POST | `/chat/completions` | 대화 완성(스트리밍은 `chat.completion.chunk` + `[DONE]` 반환, 도구/이미지 포함) |

### OpenAI Responses (`/v1/responses` 또는 `/openai/v1/responses`)

| 메서드 | 엔드포인트 | 기능 |
|------|------|------|
| POST | `/responses` | Responses API(스트리밍은 명명 이벤트 + 단조 증가 `sequence_number`, `[DONE]` 없음; `previous_response_id`는 400 반환) |

### Anthropic 호환 (`/v1` 대화 진입점; `/claude/v1` 명시적 프리픽스)

| 메서드 | 엔드포인트 | 기능 |
|------|------|------|
| POST | `/v1/messages` | Messages(스트리밍/도구/이미지) |
| POST | `/v1/messages/count_tokens` | 토큰 수 추정 |
| GET | `/claude/v1/models` | 모델 목록(Anthropic 형태, OpenAI `/v1/models`와의 충돌 회피) |
| POST | `/claude/v1/messages` · `.../count_tokens` | 명시적 프리픽스 변형 |

### Gemini 네이티브 (`/v1beta` 또는 `/gemini/v1beta`)

| 메서드 | 엔드포인트 | 기능 |
|------|------|------|
| GET | `/models` | 모델 목록 |
| POST | `/models/{m}:generateContent` | 콘텐츠 생성(비스트리밍) |
| POST | `/models/{m}:streamGenerateContent` | 스트리밍 생성(`?alt=sse`, camelCase) |

### 관리 / 사용자 / 운영

| 메서드 | 엔드포인트 | 기능 |
|------|------|------|
| GET | `/admin` · `/api/admin/*` | 관리 패널 + 관리 인터페이스(`adminApiKey`, key를 하나도 설정하지 않으면 개방: 자격 증명 CRUD / 로그인 / API-KEY / 사용량 / 로그 / 잔액 / 설정 / 업데이트 확인 / 재시작) |
| GET | `/user` · `/api/user/*` | 사용자 패널 + 인터페이스(자신의 API-KEY) |
| GET | `/health` · `/v1/ping` | 헬스 체크(인증 불필요) |

</details>

> URL 안의 `localhost:8080`은 예시일 뿐이며, 포트는 `PORT`/`config.json`으로 설정하므로 배포 환경에 맞게 교체하십시오.
>
> 인증 게이트는 `Authorization: Bearer` > `x-api-key` > `x-goog-api-key` > 쿼리(`?api_key=` > `?token=` > `?key=`) 순으로 어느 채널이든 받아들입니다. Gemini 네이티브의 `x-goog-api-key`와 `?key=`도 지원하므로 공식 `google-genai` SDK는 `base_url`만 바꾸면 됩니다. 바뀌어야 하는 건 **값**으로, 언제나 **본 서비스의** API Key를 넘기고 실제 Google/OpenAI 벤더 키를 넘기지 마십시오.

---

## ⚙ 설정

우선순위: **명령줄 인자 > 환경 변수 > `config.json` > 내장 기본값**. 명령줄 인자는 두 개뿐입니다: `-c/--config`(설정 파일 경로)와 `--credentials`(자격 증명 파일 경로, 주지 않으면 `CREDENTIALS_PATH`/`config.json`/기본값 순으로 결정). 마운트 볼륨 `./data`에 `config.json`, `credentials.json`, 로그 및 런타임 상태가 저장됩니다.

> 자격 증명 경로는 사용량 통계(`stats/`), API-KEY 저장소(`api_keys.json`), 잔액 캐시가 기록되는 디렉터리까지 함께 결정합니다 — 모두 `credentials.json`의 상위 디렉터리를 사용합니다. 내장 기본값은 `-c`로 지정한 설정 파일이 있는 디렉터리를 기준으로 결정되며, 컨테이너는 `-c /app/data/config.json`으로 기동하므로 기본 경로가 `/app/data/credentials.json`, 즉 마운트 볼륨 안이 됩니다. 경로를 직접 지정할 때는 반드시 마운트 볼륨 안을 가리키게 하십시오. 그러지 않으면 컨테이너를 다시 만드는 순간 유실됩니다.

**환경 변수**(`.env.example` 참조):

| 변수 | 필수 | 기본값 | 설명 |
|------|------|--------|------|
| `API_KEY` | ✅ | — | 외부 호출 키(비워두면 프로토콜 엔드포인트 개방 액세스, 시작 시 경고) |
| `ADMIN_API_KEY` | ❌ | `API_KEY`로 폴백 | 관리자 전용 독립 인증 키; `API_KEY`와 함께 설정하지 않으면 `/api/admin/*`가 개방되므로 공개 배포 시 필수 |
| `HOST` | ❌ | `127.0.0.1`(이미지 내장 `0.0.0.0`) | 리스닝 주소 |
| `PORT` | ❌ | `8080` | 서비스 포트(compose의 포트 매핑과 헬스체크가 모두 이 값을 따름) |
| `REGION` | ❌ | `us-east-1` | 기본 AWS region(계정 `profileArn` 내 region 우선) |
| `LOAD_BALANCING_MODE` | ❌ | `priority` | 부하 분산: `priority`(현재 계정을 계속 사용하고 사용할 수 없게 되면 우선순위 숫자가 작은 계정으로 전환) / `balanced`(weight 가중 라운드로빈) |
| `MAX_RPM_PER_CREDENTIAL` | ❌ | `0` | 계정당 분당 요청 상한, `0` = 무제한 |
| `CREDENTIALS_PATH` | ❌ | `credentials.json`(`-c` 설정 파일과 같은 디렉터리 기준, 컨테이너에서는 `/app/data/credentials.json`) | 자격 증명 파일 경로; 명령줄 `--credentials`가 우선 |
| `KIRO_API_KEY` | ❌ | 없음 | Kiro API 키(`ksk_` 접두사) 하나만으로 서비스를 기동합니다: 시작 시 계정 풀에 병합되어 그대로 저장되며, 동일한 키는 중복 가져오지 않습니다. 마운트 볼륨에 자격 증명 파일이 없어도 이것만으로 실행됩니다 |

**`data/config.json`**(camelCase, 모두 선택; `logCapacity`는 여기서만 설정):

```json
{
  "host": "0.0.0.0",
  "port": 8080,
  "region": "us-east-1",
  "apiKey": "sk-당신의외부호출키",
  "adminApiKey": "선택,관리자 전용",
  "credentialsPath": "/app/data/credentials.json",
  "loadBalancingMode": "priority",
  "maxRpmPerCredential": 0,
  "logCapacity": 5000,
  "kiroVersion": "1.7.25",
  "upstreamEndpoint": "ide-runtime",
  "kiroCliVersion": "3.10.2",
  "systemVersion": "win32#10.0.22631",
  "nodeVersion": "24.22.1"
}
```

`upstreamEndpoint`는 `ide-runtime`(기본값), `cli`, `ide`(이전 호스트, 업스트림에서 중단되어 예비용) 중 하나이며 `kiroCliVersion` 기본값은 `3.10.2`입니다. 자격 증명 파일에는 선택적으로 `provider`(`social`, `builder_id`, `idc`, `api_key`), `profileArn`, 계정별 `endpoint`(같은 값, 전역 설정보다 우선)를 지정할 수 있습니다.

- `logCapacity`: 실시간 로그 링 버퍼 개수, `>0`이면 로그 캡처 활성화(관리 패널 로그 페이지 재생/SSE), `0`이면 비활성화(로그 엔드포인트 503 반환); 기본값 `5000`.
- `kiroVersion`/`systemVersion`/`nodeVersion`: 업스트림 요청에 사용하는 클라이언트 버전 번호, 설정에서 주입.

---

## ⚠ 주의사항

1. **외부 배포 시 반드시 `API_KEY`와 `ADMIN_API_KEY` 설정**: `API_KEY`를 비워두면 프로토콜 엔드포인트가 개방 액세스됩니다(시작 시 경고). `adminApiKey`/`apiKey`를 모두 설정하지 않으면 `/api/admin/*`도 똑같이 개방되어 자격 증명, API-KEY, 인증 설정을 누구나 바꿀 수 있습니다. `/admin`, `/user` 패널 본체는 언제나 인증이 걸려 있지 않습니다(실제 게이트는 그 뒤의 `/api/**` 인터페이스에 있습니다); 베어메탈 배포 시 `HOST=0.0.0.0` 변경에 주의하십시오.

2. **사용 가능한 모델은 계정 구독 등급에 따라 결정**: 무료 등급(KIRO FREE)은 일반적으로 `claude-sonnet-4.5`만 허용합니다. 계정이 요청한 모델을 지원하지 않으면 다른 계정으로 재시도하고, 모든 계정이 지원하지 않을 때만 `400`(`INVALID_MODEL_ID`)을 반환합니다. 계정 상태에는 영향이 없습니다.

3. **토큰 자가 치유**: 토큰 만료 시 메모리 내에서 자동 갱신하고 `credentials.json`에 원자적으로 저장합니다. 진짜 자격 증명 무효만 영구 비활성화합니다. 스로틀 같은 일시적 실패는 쿨다운 후 자동으로 복구되고, 한도가 소진되었거나 업스트림이 정지한 계정은 사용이 중지됩니다.

4. **스트리밍 출력**: 네 가지 프로토콜 모두 스트리밍을 지원합니다; `stream:false`일 때도 서비스 내부에서는 여전히 이벤트 스트림을 디코딩하고, 수집 완료 후 전체 JSON을 한 번에 반환합니다. 업스트림 오류나 스트림 도중의 전송 중단이 발생하면 해당 프로토콜의 오류 이벤트로 스트림을 끝내며, 정상 완료로 위장하지 않습니다; `max_tokens` 도달이나 컨텍스트 소진으로 잘린 경우에도 그 잘림 사유를 그대로 보고합니다.

5. **네트워크 환경**: 배포 서버는 `*.kiro.dev`(기본 엔드포인트)와 `*.amazonaws.com`에 액세스할 수 있어야 합니다. 대화형 로그인은 `*.awsapps.com`도 사용합니다.

---

## 🗂 프로젝트 구조

```
kiro2api/
├── src/
│   ├── main.rs / cli.rs / lib.rs   # 진입점, CLI, 라이브러리 루트
│   ├── config.rs                   # 설정(env > config.json > 기본값)
│   ├── http.rs                     # 아웃바운드 HTTP 클라이언트(타임아웃 하드 리밋)
│   ├── logcap.rs                   # 실시간 로그 링 버퍼 + SSE 브로드캐스트
│   ├── server/                     # axum 라우트 조립, 통합 인증 게이트
│   ├── protocol/                   # 4개 프로토콜 어댑터
│   │   ├── anthropic/              #   Anthropic Messages(중추 모 포맷 + relay 코어)
│   │   ├── openai/                 #   OpenAI Chat Completions
│   │   ├── responses/              #   OpenAI Responses
│   │   └── gemini/                 #   Gemini 네이티브 v1beta
│   ├── kiro/                       # Kiro 데이터 플레인
│   │   ├── pool.rs                 #   계정 풀(부하 분산 + 실패 분류 + 쿨다운)
│   │   ├── provider.rs             #   업스트림 요청 발송
│   │   ├── convert.rs              #   모델 매핑 + 요청/응답 변환
│   │   ├── ensure_fresh.rs / refresh.rs  # 토큰 싱글플라이트 갱신
│   │   ├── eventstream/            #   AWS eventstream 프레임 디코딩
│   │   └── login/                  #   Builder ID / IAM SSO / 소셜 로그인 플로우
│   ├── admin/                      # /api/admin/* 관리 인터페이스
│   ├── user/                       # /api/user/* 사용자 인터페이스
│   ├── apikey/                     # API-KEY 저장 및 검증
│   ├── balance/                    # 잔액 캐시(TTL)
│   ├── stats/                      # 사용량/실패/스로틀 통계 + 가격
│   ├── models_cache/               # 동적 모델 목록 캐시
│   └── webui/                      # rust-embed 정적 패널 서비스(admin-ui-v2/, user-ui/dist)
├── admin-ui-v2/                    # 정적 관리 패널(HTML/CSS/JS, 컴파일 시 임베드)
├── user-ui/                        # 사용자 패널(빌드 산출물 임베드)
├── data/                           # 지속화 데이터(Docker 볼륨 마운트)
│   ├── config.json                 #   런타임 설정
│   └── credentials.json            #   Kiro 계정 자격 증명
├── docs/                           # 5개 언어 문서(README/USAGE/DEPLOY/API/SPONSORS)
├── Dockerfile                      # 멀티스테이지 빌드(멀티 아키텍처, non-root)
├── docker-compose.yml              # 오케스트레이션 설정
├── Cargo.toml / Cargo.lock
└── .env.example
```

---

## 🗺 로드맵

- [x] 4개 프로토콜 프런트엔드(OpenAI / Anthropic / OpenAI-Responses / Gemini)
- [x] Anthropic Messages 중추 모 포맷 + 통합 중계 코어
- [x] 스트리밍(SSE) + 함수 호출 실전달 + 이미지 멀티모달
- [x] Kiro 계정 풀(다중 계정 스케줄링, 실패 시 쿨다운, 부하 분산)
- [x] 토큰 싱글플라이트 자동 갱신 + 원자적 저장
- [x] 실패 시 백오프 + 다른 계정으로 재시도
- [x] body-aware 실패 분류(자격 증명 무효는 영구 비활성화, 일시적 실패는 쿨다운 후 복구, 한도 소진은 사용 중지)
- [x] 통합 인증 게이트(Bearer / x-api-key / x-goog-api-key / 쿼리 키 `?api_key=`·`?token=`·`?key=`)
- [x] 웹 관리 패널(자격 증명/로그인/API-KEY/사용량/로그/잔액/설정)
- [x] 사용자 패널(보유자가 자신의 API-KEY로 로그인)
- [x] 3가지 대화형 로그인 플로우(Builder ID / IAM SSO / 소셜 토큰)
- [x] 일별/계정별 사용량 통계(클라이언트 IP 및 계정 라벨 포함)
- [x] 실시간 로그(SSE) + 잔액 캐시 + 동적 모델 목록
- [x] 통합 예시(프로토콜×언어 복사 가능 스니펫)
- [x] 서비스 재시작 + 버전 업데이트 확인(GitHub Release 비교)
- [x] Docker 멀티 아키텍처(amd64/arm64) 배포 + CI
- [ ] `/admin`, `/user` 패널 본체 인증
- [ ] GitHub Actions 자동 빌드 및 이미지 게시

---

## ☕ 후원 & 기여

도움이 되셨나요? 작성자에게 커피를 사주거나 WeChat 그룹에 가입하여 지원을 받으세요. 자세한 내용은 [SPONSORS.md](SPONSORS.md)를 참조하세요. QR 코드는 관리 패널 대시보드에서 확인할 수 있습니다.

kiro2api는 주로 개인이 유지 관리하며, 코드, 문서, 수정 또는 PR을 통한 참여를 환영합니다.

**기여 방법:**

1. 이 저장소를 포크하기
2. 브랜치 생성 `git checkout -b feature/your-feature`
3. 코드 커밋 `git commit -m "feat: add something"`
4. 푸시 및 풀 리퀘스트 생성

---

## 🙏 감사의 말

[Issues](https://github.com/xwteam/kiro2api/issues)에서 버그 재현, 로그, 호환성 피드백, 기능 제안을 제출해 주신 모든 사용자에게 감사드립니다. 이러한 피드백이 계정 풀, 토큰 자가 치유, 실패 시 재시도, 다중 프로토콜 호환, 웹 패널 등 핵심 기능의 발전을 직접적으로 이끌었습니다.

---

## 📄 라이선스

이 프로젝트는 [MIT 라이선스](../../LICENSE)를 채택합니다:

- **허용**: 개인 학습, 연구, 자체 배포, 2차 개발
- **요구**: 저작권 및 라이선스 고지 유지

이 프로젝트는 Amazon / AWS / Kiro와 무관합니다. 사용자는 스스로 위험을 부담하고 관련 서비스 약관을 준수해야 합니다.

---

<div align="center">
  <sub>Built with Rust + axum + tokio | Powered by Kiro (CodeWhisperer)</sub>
</div>
