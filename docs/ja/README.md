<div align="center">

<img src="../logo.png" width="128" height="128" alt="kiro2api">

<h1>kiro2api</h1>
<h3>マルチプロトコル AI 中継 · Kiro バックエンド</h3>
<p>単一コードベースで OpenAI / Anthropic / OpenAI-Responses / Gemini の 4 大 AI SDK に同時対応、Kiro（CodeWhisperer）バックエンドが Claude 系モデルを統一提供、純非同期 Rust アーキテクチャ、Docker で高速デプロイ。</p>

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
  <a href="#-最近の更新">最近の更新</a> &bull;
  <a href="#-主な機能">主な機能</a> &bull;
  <a href="#-システム要件">システム要件</a> &bull;
  <a href="#-クイックデプロイ">クイックデプロイ</a> &bull;
  <a href="#-統合例">統合例</a> &bull;
  <a href="#-api-エンドポイント">API エンドポイント</a> &bull;
  <a href="#-設定">設定</a> &bull;
  <a href="#-重要な注意事項">重要な注意事項</a> &bull;
  <a href="#-ロードマップ">ロードマップ</a>
</p>

<p>
  📖 ドキュメント：<a href="../zh-CN/README.md">简体中文</a> | <a href="../zh-TW/README.md">繁體中文</a> | <a href="../en/README.md">English</a> | 日本語 | <a href="../ko/README.md">한국어</a>
</p>

<br>

<a href="https://github.com/xwteam/kiro2api/issues"><img src="https://img.shields.io/github/issues/xwteam/kiro2api?style=flat-square" alt="Issues"></a>
<a href="https://github.com/xwteam/kiro2api/stargazers"><img src="https://img.shields.io/github/stars/xwteam/kiro2api?style=flat-square" alt="Stars"></a>

</div>

---

> [!NOTE]
> このプロジェクトは研究と学習目的のみです。責任を持って使用し、商業目的での使用は禁止です。

> [!WARNING]
> このプロジェクトは Amazon / AWS / Kiro と無関係です。Kiro（CodeWhisperer）バックエンドをマルチプロトコル互換 API としてラップしており、関連する利用規約に違反する可能性があります。自己責任で使用してください。作者はアカウント停止やデータ損失に対して責任を負いません。

> [!TIP]
> バックエンドは Kiro（CodeWhisperer）アカウントプールです。**利用可能なモデルはアカウントのサブスクリプション階層に依存します**：無料階層（KIRO FREE）は通常 `claude-sonnet-4.5` のみを許可し、opus/GPT などはより上位の階層が必要です。サポートされていないモデルを要求すると明示的に 400（`INVALID_MODEL_ID`）を返し、黙って失敗することはありません。

> [!IMPORTANT]
> `apiKey`/`API_KEY` が空で、かつ管理パネルで API-KEY を 1 件も作成していない場合、プロトコルエンドポイントは**オープンアクセス**になります（起動時に警告）。API-KEY を 1 件でも作成すると、以降は有効な API-KEY が必要です。外部デプロイでは必ず設定してください。管理インターフェース `/api/admin/*` は `adminApiKey`（未設定時は `apiKey` にフォールバック）を設定して初めて保護されます——**どちらのキーも未設定なら、管理インターフェースもパネル同様に誰でも叩ける状態**で、認証情報の追加・削除も認証キーの書き換えも自由にできてしまいます。`/admin`・`/user` パネル本体は常に認証されません。インターネットに公開するなら `ADMIN_API_KEY` の設定が必須です。コンテナイメージには `HOST=0.0.0.0` が組み込まれています。ベアメタルデプロイでは `HOST` を安易に `0.0.0.0` に変更しないでください。

---

## 📝 最近の更新

> 以下の表は**直近 10 件**のみです。完全な変更ログは [CHANGELOG.md](../../CHANGELOG.md) を参照してください。

| 日付 | 更新内容 |
|------|----------|
| 2026-12-24 | v0.23.3 - 🛠️ **小さな不具合をまとめて修正**。スロットルログに上流の 429 が漏れなく記録されます。枠切れのアカウントが再起動後に「正常」と表示されることはなくなりました。一括インポートは指定した優先度と重みを使用します。Web 検索はストリーミングに対応しました。既存アカウントの追加時は保存されなかったことを表示します。プロキシの認証情報だけを削除できます。使用量ダイアログは表示言語に従います。 |
| 2026-12-24 | v0.23.2 - 🛠️ **アカウント編集でプロキシの変更が保存されない問題を修正**。変更は保存され、新しいリクエストからすぐに適用されます。編集画面で現在のプロキシを確認・解除でき、使用できないプロキシ URL は保存成功と表示せずエラーを返します。 |
| 2026-12-24 | v0.23.1 - 🛠️ **管理パネルの Gemini 統合サンプルを修正**。以前の例はそのままコピーすると 404 になりました。base URL はポートまでとし、API バージョンは `v1beta` を別途指定します。あわせてソースコメントを整理しました。その他の動作は変わりません。 |
| 2026-12-12 | v0.23.0 - 🎯 **既定の Kiro CLI バージョンを 3.10.2 に更新**。既定 `kiroCliVersion` `3.3.0` → `3.10.2`、その他の動作は変わりません。対話/モデル一覧/残高/Web 検索はいずれも動作確認済み。CLI エンドポイントは引き続き任意で、既定は ide-runtime のまま。 |
| 2026-12-12 | v0.22.0 - 🎯 **既定の Kiro IDE バージョンを 1.7.25 に更新**。既定 `kiroVersion` `1.4.178` → `1.7.25`、内蔵 agent ランタイム(KAS) `0.66.102-hotfix.1` → `0.66.164`、その他の動作は変わりません。対話/モデル一覧/残高/Web 検索はいずれも動作確認済み。 |
| 2026-11-15 | v0.21.0 - 🎯 **「IDE 新接続先」エンドポイントを追加し既定に**。上流の旧ホストは停止済みのため、新サービス `runtime`/`management.kiro.dev` を使用します。`upstreamEndpoint` は `ide`(旧ホスト・予備)/`ide-runtime`(既定)/`cli`。対話/モデル一覧/残高/Web 検索はいずれも動作確認済み。未設定の環境は更新後、停止済みの旧ホストから自動的に切り替わります。 |
| 2026-11-15 | v0.20.0 - 🛠️ **旧クライアントバージョンは上流で無効化されたため、この版への更新が必須です**。① IDE の既定値は 1.4.178。`kiroVersion` に `0.11.107` を明示している場合は変更または削除してください。② `profileArn` を自動補完・保存します。バージョン無効化や profile の設定エラーでアカウントにペナルティは科さず、profile に問題のあるアカウントは次のアカウントで再試行します。③ CLI 端点を選択可能。管理画面で公式バージョンの確認とクライアント識別情報の変更ができ、再起動後に反映されます。 |
| 2026-11-06 | v0.19.0 - 🛠️ **ストリーミングのアカウント状態と使用量記録を修正し、冒頭のアカウント切替を統一**。① 正常終了時のみ成功とし、途中のエラーは失敗、クライアント切断はアカウント状態に影響しません。② 先読みは実際の内容を待ち、計量後のエラーや半端なフレームでの切断でも切り替え、全アカウントが冒頭で拒否した場合は非 200 を返します。③ 出力も上流の計量もない失敗は記録せず、消費のある失敗は `failed: true`、消費のあるクライアント切断は `false` とし、集計では失敗状態に応じて重複を除きます。 |
| 2026-11-06 | v0.18.1 - 🛠️ **通常イベントのエラーを成功扱いせず、アカウントのトークン保存を修正**。① 上流のエラーイベントを例外フレームと同様に扱い、4 プロトコルでエラーを返し、スロットルをアカウントプールに通知します。② IAM Identity Center / Builder ID のログインと更新では `accessToken` を保存します。既存の認証情報は移行不要で、次回の更新時に自動修正されます。 |
| 2026-11-06 | v0.18.0 - 🛡️ **上流の回答拒否を空の正常応答として扱わなくなりました**。4 種類のプロトコルで、ストリーミング・非ストリーミングともに固有の拒否終了を返し、拒否前の本文を保持します。クライアントは終了理由を確認し、拒否されたターンのツール呼び出しを実行しないでください。 |
| 2026-08-19 | v0.17.2 - 📄 **ドキュメントのみの修正。コードは v0.17.1 と完全に同一で、再デプロイは不要です**。①多言語 README の更新履歴のうち 9 行が誤った言語でした(繁体字に簡体字、日本語と韓国語に英語)。2 種類の文面を 6 ファイルに流用し、言語ごとに書いていなかったのが原因です。現在は全 60 行を 1 行ずつ確認済みです。②5 つの API.md にバージョン契約が欠けていました —— v0.15.0 は日本語・韓国語・繁体字の 3 つに存在せず、しかもその版はサーバー側組み込み検索が実際に繋がった版(`server_tool_use` / `web_search_tool_result` を追加)で、この 3 言語の読者には全く見えていませんでした。v0.16.0 は 5 つすべてで欠落。現在は揃っています。③v0.17 の契約文を追加し、古いバージョン番号の残りを一掃しました |
| 2026-08-11 | v0.17.1 - 🩹 **v0.17.0 で入った回帰の修正**:3 つのプロトコル(OpenAI/Gemini/Responses)のストリーム出口が**応答の末尾を飲み込む**ことがありました。前版で thinking 除去を組み込んだ際、スプリッタへの「投入」だけを繋ぎ「ストリーム終端での吐き出し」を繋いでいませんでした——スプリッタはチャンクをまたいだ半端な `<thinking` を捕まえるため末尾数バイトを保留し、終端の flush で放出します。これが無いと応答の末尾に `<` が現れるだけで(コード中の `<div`、`<Component` は非常によくある)その部分が永久に失われます。ネイティブ Anthropic 出口は当初から正しく、今回新たに繋いだ 3 つで漏れていました |
| 2026-08-10 | v0.17.0 - 🎯 **過去の修正すべてに同じ問いを:本当に全呼び出し箇所へ届いたか**。共通関数を直しても、ある呼び出し側だけ切り替わっていない——あるいは同名のプライベート関数が共通実装を覆い隠し、全体検索では「統一済み」に見えてしまう。今回 26 箇所を発見し、直した後の再点検でさらに 6 箇所が中途半端だったと判明、すべて修正。主なもの:①**200 でもイベントストリーム内に exception があるのに成功として記録**——200 を受け取った時点で勝敗が確定するため、不良アカウントは決して降格されず再試行もされない;②**旧の有効化/無効化 API は永続化せず、通常停止(docker stop)ではプールを一切フラッシュしない**——コンテナ再起動のたびに枠/停止/machineId の判定を忘れ、利用者の枠で学び直す;③トークン延命が別の可用性判定を持ち「枠切れ」の一段が欠落、拒否済みアカウントを更新し続けていた;④**短縮した工具名の復元が 4 つのストリーム出口のうち 1 つにしか無く**、他 3 プロトコルではクライアントが宣言していない工具名を受け取る。追加:OpenAI/Gemini/Responses で extended thinking(応答側の thinking 除去も同時に——有効化だけして除去しないと本文へ混入し逆効果)、この 3 つにセッション識別子、Gemini ストリームの SSE キープアライブ、CORS、`KIRO_API_KEY` 環境変数 |
| 2026-08-10 | v0.16.0 - 🔍 **もう一度独立レビューを実施し 6 箇所を発見——いくつかは過去の修正が半分しか届いていなかったもの**。①リクエスト番号の形式修正が**5 箇所中 3 箇所にしか届いていなかった**:balance と models_cache が同名の旧生成器を各自プライベートに持ち共通実装を覆い隠していたため、全体検索では「統一済み」に見えていた;②**ログイン処理でリクエストヘッダが不足**し、更新チェーンとも揃っていなかった。現在は両者が同じ実装を共用;③**region が 3 つのチェーンで別々**(データプレーンは profileArn、残高/モデルは裸の cred.region)→ 残高が永久に取得できない;④history 内のツール名が短縮を経ておらず tools 一覧の短縮名と一致しない;⑤**優先度を変えても再選択が起きない**(スティッキー下では変更が無意味);⑥**全アカウント停止後の自己回復が無い**——上流が一時的に荒れて全部停止扱いになると、誰かが再起動するまでプールは完全に使用不能。他:README の更新履歴は直近 10 件のみ、全文は CHANGELOG へ |
| 2026-08-10 | v0.15.0 - 🔁 **枠切れのアカウントを再起動のたびに学び直さなくなりました**(利用者から直接の指摘:「枠を使い切ったアカウントは無効化済みのはずなのに、なぜ無効なアカウントへリクエストが行くのか?」)。無効化はされていましたが**メモリ上だけ**でした——以前、一度の不調でアカウントを恒久的に書き殺さないよう実行時の停止は永続化しない方針にしており、枠切れはまさに**明確な復帰時刻がある**種類だったのです。結果、リリースのたびに「誰が枠切れか」を忘れ、**利用者のリクエスト**で再発見していました(実測:最初の 2 回が 502、3 回目でようやく成功)→ 現在は復帰時刻つきで永続化し、再起動後も記憶、時刻が来れば自動でプールへ復帰します。復帰時刻は上流の `nextResetAt` を優先し、無ければ翌月 1 日で見積もります。他:**サーバー側組み込み検索 `web_search` が実際に繋がりました** —— 従来はこのツール宣言を「許容」するだけ(400 を返さない)で実際には検索せず、モデルが普通の文章を返すのをクライアントは検索済みと思い込んでいました。現在この種の要求はデータプレーンへ入る前に横取りし、上流 `/mcp` 端点の結果から `server_tool_use` + `web_search_tool_result` を合成します |

---

## 🌟 主な機能

> 📖 詳細な使用ガイド：[USAGE.md](USAGE.md)

### 🔌 4 プロトコルフロントエンド、1 つのバックエンド

- 単一サービスで **OpenAI Chat**、**Anthropic Messages**、**OpenAI Responses**、**Gemini ネイティブ** の 4 種類の SDK 形式を同時提供
- 内部では **Anthropic Messages をハブ母形式**とし、その他のプロトコルは双方向変換後に同一の中継カーネルを再利用
- 各プロトコルとも**ストリーミング（SSE）**、**関数呼び出し（ツール）の真の透過**、**画像入力（マルチモーダル）**に対応
- **デュアルプレフィックスマウント**：各プロトコルは標準ベアプレフィックスと明示的なベンダープレフィックス（`/openai/v1`、`/claude/v1`、`/gemini/v1beta`）を同時に公開し、主要 SDK は `base_url` を設定するだけでそのまま利用可能

### 🔐 統一認証ゲート

- **6 チャネル**を優先順位順に受理：`Authorization: Bearer` > `x-api-key` > `x-goog-api-key` > `?api_key=` > `?token=` > `?key=`、定数時間比較、失敗時は即座に `401`
- `adminApiKey`（未設定時は `apiKey` にフォールバック）が `/api/admin/*` を保護、両方とも未設定ならこのゲートはオープンモード；保有者は自身の **API-KEY** で `/api/user/*` にアクセス
- `/health`、`/v1/ping` などの疎通確認エンドポイントは認証不要

### 🔄 アカウントプールとトークン自己修復

- **複数アカウントのスケジューリング**：`priority`（既定。現在のアカウントを使い続け、使えなくなったら優先度の数値が小さい順に切り替え）と `balanced`（`weight` による加重ラウンドロビン）の 2 戦略、管理パネルで実行中に切り替え可能
- アカウントごとに独立した RPM 制限；失敗は種類別（永久失効 / 曖昧な認証 / 枠切れ / 一時的な失敗）に処理
- トークン期限切れ時に**自動メモリ内リフレッシュ**（シングルフライト協調で並行リフレッシュによる 401 カスケードを回避）、リフレッシュ成功時は `credentials.json` にアトミック書き込み
- Builder ID デバイスコード / IAM SSO 認可コード / 社交トークンの 3 種類のログインフローに対応、認証情報は既存の Kiro データをドロップインで利用可能

### 🔀 失敗時の再試行

- `429`、`5xx`、ネットワークエラーはバックオフ後に別のアカウントで再試行し、1 リクエストで試すのは最大 3 アカウント
- 枠切れや、アカウントがモデルに対応していない場合は、この回数に数えず次のアカウントへ切り替え；リクエスト自体の誤りは再試行せず、アカウントにも影響せず、理由をそのままクライアントに返す
- body-aware 失敗分類：永久に無効化するのは認証情報が本当に失効した場合だけ。スロットリングなどの一時的な失敗はクールダウン後に自動で復帰し、枠切れや上流に停止されたアカウントは使用を停止

### 🖥 Web 管理パネル

- 内蔵の静的管理コンソール（`/admin`）、`adminApiKey` でログイン、`/api/admin/*` の豊富な API で駆動
- **ダッシュボード**：稼働時間のリアルタイムカウンター、全体の残余ポイント、システム情報（バージョン/Rust/OS/メモリ/CPU/PID/実行モード）、スポンサー QR コードカード（リモート設定をリアルタイム取得）、**更新チェック**（GitHub Release との比較、ダイアログで現在の UI 言語のリリースノート + アップグレードコマンドを表示）
- **アカウント管理**：CRUD、3 種類の対話型ログイン、一括インポート（1 件ずつ疎通検証 + 重複排除）、優先度/重み、残高照会
- **モデルテスト**：パネルから任意のモデルへテストリクエストを送信して疎通を確認；カスタム key が未作成の場合はマスター API キーへフォールバック
- **API-KEY 管理**：発行/無効化/ラベル変更、key 別の使用量とページ分割記録；key ごとの消費上限は 4 つのプロトコルフロントエンド（Anthropic / OpenAI / OpenAI-Responses / Gemini）すべてで有効
- **使用量統計**：日次/アカウント別、クライアント IP とアカウントラベルを含む、日単位のドリルダウン
- **リアルタイムログ**：構造化テーブル + 方向フィルター + 検索 + ページネーション + SSE リアルタイムプッシュ + ダウンロード
- **設定**：実行中の負荷分散/認証キー切り替え、統合例（プロトコル×言語のコピー可能なスニペット）、**ワンクリックサービス再起動**
- 上部コントロールバー：稼働状態バッジ、GitHub、再起動、ダーク/ライトテーマ、5 言語切り替え

### 👤 ユーザーパネル

- 内蔵のユーザーコンソール（`/user`）、保有者が自身の **API-KEY** でログイン（admin 権限不要）
- その key の割り当て・累計使用量・ページ分割記録を確認、`/api/user/*` で駆動

### 🧭 モデル名マッピング

- クライアントが渡すモデル名を**小文字部分文字列**マッチで Kiro 内部モデルに対応（マッチしない場合 → `400`）
- プロトコル側の `/models` エンドポイント（OpenAI / Anthropic / Gemini）は、いずれも同じ**内蔵カタログ**（現在 18 モデル、並び順も同じ）を返し、アカウントプールもサブスクリプション階層も参照しません——載っているモデルでも階層が足りなければ `400` になります
- アカウントで使えるモデルは `GET /api/admin/models` を参照（各アカウントの上流モデル一覧の**和集合**。空なら同じ内蔵カタログ）

### ⚡ 高性能アーキテクチャ

- **Rust + axum 0.8 + tokio** ベース、全経路が非同期ノンブロッキング
- AWS eventstream フレームデコード、アカウントプールはロック保持のクリティカルセクションを最小化、ネットワーク送出後即座に解放
- 強型 serde 検証、各プロトコルごとに独立したアダプターモジュール
- マルチステージ Docker ビルド、非 root 実行（gosu）、マルチアーキテクチャイメージ、ヘルスチェック

---

## 📋 システム要件

| 依存関係 | バージョン | 説明 |
|---------|-----------|------|
| Rust | 2024 edition | ソースからビルドする場合のみ必要；Docker デプロイではローカルインストール不要 |
| Docker | 20.10+ | Docker デプロイ推奨 |
| Kiro アカウント | — | 有効な Kiro（CodeWhisperer）認証情報が必要（Builder ID / IdC / 社交ログイン） |
| アーキテクチャ | amd64 / arm64 | 公式イメージはマルチアーキテクチャ、自動的にマッチ |

> [!TIP]
> Docker デプロイではローカル Rust 環境のインストール不要、Docker と有効な Kiro 認証情報があれば十分です。

---

## ⚡ クイックデプロイ

> 📖 詳細なデプロイガイド：[DEPLOY.md](DEPLOY.md)

> **前提条件**：有効な Kiro（CodeWhisperer）アカウント認証情報が必要です。

### 1. Kiro 認証情報を取得

Kiro クライアント / 既存の Kiro 認証情報から以下のフィールドをエクスポートするか、管理パネルの 3 種類の対話型ログイン（Builder ID デバイスコード / IAM SSO 認可コード / 社交トークン）でその場で取得します：

| フィールド | 説明 |
|-----------|------|
| `accessToken` / `refreshToken` | アクセストークンとリフレッシュトークン（期限切れ時に自動リフレッシュ） |
| `expiresAt` | トークンの有効期限（RFC3339） |
| `authMethod` | `social`（`profileArn` 付き）または `idc`（`clientId`/`clientSecret` 付き） |

### 2. Docker デプロイ

```bash
# リポジトリをクローン
git clone https://github.com/xwteam/kiro2api.git
cd kiro2api

# 環境ファイルを作成
cp .env.example .env
```

`.env` を編集し、少なくとも 1 つの外部呼び出しキー `API_KEY` を設定：

```env
API_KEY=sk-あなたの外部呼び出しキー
# 管理端の独立キー。公開デプロイでは必須（未設定なら /api/admin/* は API_KEY にフォールバック、両方とも未設定なら無認証）。
# 不要なら行ごとコメントアウトしてください（空値で書いた場合も未設定と同じ扱いで、config.json に設定済みのキーは残ります）。
ADMIN_API_KEY=sk-あなたの管理端キー
```

Kiro アカウント認証情報を `data/credentials.json` に配置（配列、既存の Kiro 認証情報をそのままドロップイン可能）：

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

サービスを起動：

```bash
mkdir -p data
docker compose up -d
```

ログを確認して起動成功を確認：

```bash
docker compose logs -f
# アカウントプール準備完了、ポート待受のログが表示されれば起動成功
```

### 3. 検証

```bash
# ヘルスチェック
curl http://localhost:8080/health
# {"service":"kiro2api","status":"ok","version":"0.23.3"}

# 利用可能なモデルを表示
curl http://localhost:8080/v1/models \
  -H "Authorization: Bearer sk-あなたのAPIキー"

# テストリクエストを送信
curl -X POST http://localhost:8080/v1/chat/completions \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-あなたのAPIキー" \
  -d '{"model":"claude-sonnet-4.5","messages":[{"role":"user","content":"こんにちは"}]}'
```

AI の応答テキストが表示されればデプロイ成功。401 が返された場合、API キーを確認してください。

---

## 🧪 統合例

> [!NOTE]
> すべての API リクエストには API キーが必要です。ゲートは 6 つのチャネルを受け付け、最初に見つかった 1 つを採用します（優先順位順）：
> - `Authorization: Bearer sk-xxx`（推奨、OpenAI/Anthropic SDK 互換）
> - `x-api-key: sk-xxx`
> - `x-goog-api-key: sk-xxx`（Gemini ネイティブ）
> - `?api_key=sk-xxx` / `?token=sk-xxx` / `?key=sk-xxx`（ヘッダーを設定できないクライアント向け。公式 Gemini SDK は `?key=`）
>
> base URL は**標準ベアプレフィックス**を使用：OpenAI = `{host}/v1`、Anthropic = `{host}`（SDK が自動的に `/v1/messages` を補完）、Gemini = `{host}`（API バージョンに `v1beta` を指定、下の例を参照）。明示的なベンダープレフィックス `/openai/v1`、`/claude/v1`、`/gemini/v1beta` も使用可能。

<details>
<summary><b>OpenAI SDK（Python）</b></summary>

```python
from openai import OpenAI

client = OpenAI(
    base_url="http://localhost:8080/v1",
    api_key="sk-あなたのAPIキー",
)

resp = client.chat.completions.create(
    model="claude-sonnet-4.5",
    messages=[{"role": "user", "content": "Hello"}],
)
print(resp.choices[0].message.content)
```

</details>

<details>
<summary><b>Anthropic SDK（Python）</b></summary>

```python
import anthropic

client = anthropic.Anthropic(
    base_url="http://localhost:8080",
    api_key="sk-あなたのAPIキー",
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
<summary><b>Gemini SDK（Python）</b></summary>

```python
from google import genai

client = genai.Client(
    api_key="sk-あなたのAPIキー",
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
# ストリーミングなしリクエスト
curl -X POST http://localhost:8080/v1/chat/completions \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-あなたのAPIキー" \
  -d '{"model":"claude-sonnet-4.5","messages":[{"role":"user","content":"Hi"}]}'

# ストリーミングリクエスト
curl -X POST http://localhost:8080/v1/chat/completions \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-あなたのAPIキー" \
  -d '{"model":"claude-sonnet-4.5","messages":[{"role":"user","content":"Hi"}],"stream":true}'
```

</details>

<details>
<summary><b>関数呼び出し（ツール）</b></summary>

```python
resp = client.chat.completions.create(
    model="claude-sonnet-4.5",
    messages=[{"role": "user", "content": "北京の今日の天気は"}],
    tools=[{
        "type": "function",
        "function": {
            "name": "get_weather",
            "description": "指定した都市の天気を取得",
            "parameters": {
                "type": "object",
                "properties": {"city": {"type": "string"}},
                "required": ["city"]
            }
        }
    }]
)
```

> ツール呼び出しは 4 種類のプロトコル間で**真に透過**されます（Anthropic `tool_use` / OpenAI `tool_calls` / Gemini `functionCall`）、模倣は行いません。

</details>

---

## 📡 API エンドポイント

> 📖 詳細 API ドキュメント：[API.md](API.md)

<details>
<summary><b>クリックして完全なエンドポイント一覧を展開</b></summary>

> **デュアルプレフィックス並存**：各プロトコルは「標準ベアパス」と「明示的なベンダープレフィックスパス」を同時に提供します。ベアパスは公式 SDK が `base_url` を設定する際にサフィックス不要でそのまま利用でき、ベンダープレフィックスは 4 社を明確に区別するために使用します。

### OpenAI 互換（`/v1` または `/openai/v1`）

| メソッド | エンドポイント | 機能 |
|---------|--------------|------|
| GET | `/models` | 利用可能モデルリスト |
| POST | `/chat/completions` | チャット補完（ストリーミングで `chat.completion.chunk` + `[DONE]` を返却、ツール/画像を含む） |

### OpenAI Responses（`/v1/responses` または `/openai/v1/responses`）

| メソッド | エンドポイント | 機能 |
|---------|--------------|------|
| POST | `/responses` | Responses API（ストリーミングは名前付きイベント + 単調増加 `sequence_number`、`[DONE]` なし；`previous_response_id` は 400 を返却） |

### Anthropic 互換（`/v1` 対話入口；`/claude/v1` 明示プレフィックス）

| メソッド | エンドポイント | 機能 |
|---------|--------------|------|
| POST | `/v1/messages` | Messages（ストリーミング/ツール/画像） |
| POST | `/v1/messages/count_tokens` | トークン数推定 |
| GET | `/claude/v1/models` | モデルリスト（Anthropic 形状、OpenAI `/v1/models` との衝突を回避） |
| POST | `/claude/v1/messages` · `.../count_tokens` | 明示プレフィックスの変体 |

### Gemini ネイティブ（`/v1beta` または `/gemini/v1beta`）

| メソッド | エンドポイント | 機能 |
|---------|--------------|------|
| GET | `/models` | モデルリスト |
| POST | `/models/{m}:generateContent` | コンテンツ生成（非ストリーミング） |
| POST | `/models/{m}:streamGenerateContent` | ストリーミング生成（`?alt=sse`、camelCase） |

### 管理 / ユーザー / 運用

| メソッド | エンドポイント | 機能 |
|---------|--------------|------|
| GET | `/admin` · `/api/admin/*` | 管理パネル + 管理インターフェース（`adminApiKey` 認証、キーを一つも設定していなければオープン：認証情報 CRUD / ログイン / API-KEY / 使用量 / ログ / 残高 / 設定 / 更新チェック / 再起動） |
| GET | `/user` · `/api/user/*` | ユーザーパネル + インターフェース（自身の API-KEY 認証） |
| GET | `/health` · `/v1/ping` | 疎通確認（認証不要） |

</details>

> URL 内の `localhost:8080` は例に過ぎません；ポートは `PORT`/`config.json` で設定、あなたのデプロイに合わせて置き換えてください。
>
> 認証情報はゲートが受け付けるいずれのチャネルで渡しても構いません。優先順位は `Authorization: Bearer` > `x-api-key` > `x-goog-api-key` > クエリ（`?api_key=` > `?token=` > `?key=`）。Gemini ネイティブの `x-goog-api-key` と `?key=` も**サポートされている**ため、公式 `google-genai` SDK は `base_url` の差し替えだけで動きます。変える必要があるのは**値**——常に**本サービスの** API Key を渡してください（Google/OpenAI 本家のベンダーキーではありません）。

---

## ⚙ 設定

優先順位：**コマンドライン引数 > 環境変数 > `config.json` > 組み込み既定**。コマンドライン引数は 2 つだけです：`-c/--config`（設定ファイルのパス）と `--credentials`（認証情報ファイルのパス。省略時は `CREDENTIALS_PATH`/`config.json`/既定値で決まります）。マウントボリューム `./data` に `config.json`、`credentials.json`、ログと実行状態を格納します。

> 認証情報のパスは、使用量統計（`stats/`）・API-KEY ストア（`api_keys.json`）・残高キャッシュの保存先ディレクトリも決めます——いずれも `credentials.json` の親ディレクトリを使うためです。組み込み既定の認証情報パスは `-c` で渡した設定ファイルのあるディレクトリを基準に解決され、コンテナは `-c /app/data/config.json` で起動するので、既定ではこれらもマウントボリュームに落ちます。パスを変更する場合はマウントボリューム内を指すようにしてください。さもないとコンテナを作り直した時点で消えます。

**環境変数**（`.env.example` 参照）：

| 変数 | 必須 | デフォルト | 説明 |
|------|------|----------|------|
| `API_KEY` | ✅ | — | 外部呼び出しキー（空かつ API-KEY を 1 件も作成していない間だけプロトコルエンドポイントがオープンアクセス、起動時に警告） |
| `ADMIN_API_KEY` | ❌ | `API_KEY` にフォールバック | 管理端の独立認証キー；`API_KEY` ともども未設定だと `/api/admin/*` はオープン、公開デプロイでは必須 |
| `HOST` | ❌ | `127.0.0.1`（イメージは `0.0.0.0` 組み込み） | 待受アドレス |
| `PORT` | ❌ | `8080` | サービスポート（compose のポートマッピングとヘルスチェックもこの値に追従） |
| `REGION` | ❌ | `us-east-1` | 既定 AWS region（アカウント `profileArn` 内の region が優先） |
| `LOAD_BALANCING_MODE` | ❌ | `priority` | 負荷分散：`priority`（現在のアカウントを使い続け、使えなくなったら優先度の数値が小さい順に切り替え）/ `balanced`（weight による加重ラウンドロビン） |
| `MAX_RPM_PER_CREDENTIAL` | ❌ | `0` | アカウントあたり毎分のリクエスト上限、`0` = 無制限 |
| `CREDENTIALS_PATH` | ❌ | `credentials.json`（`-c` の設定ファイルと同じディレクトリを基準に解決；コンテナでは `/app/data/credentials.json`） | 認証情報ファイルのパス；コマンドラインの `--credentials` が優先 |
| `KIRO_API_KEY` | ❌ | なし | Kiro API キー（`ksk_` 始まり）1 本だけでサービスを起動できます：起動時にアカウントプールへ取り込み、そのまま永続化します（同じキーは二重に取り込みません）。マウントボリュームに認証情報ファイルが無くてもこれだけで動きます |

**`data/config.json`**（camelCase、すべて任意；`logCapacity` はここでのみ設定）：

```json
{
  "host": "0.0.0.0",
  "port": 8080,
  "region": "us-east-1",
  "apiKey": "sk-あなたの外部呼び出しキー",
  "adminApiKey": "任意,管理端",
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

`upstreamEndpoint` は `ide-runtime`（既定）、`cli`、`ide`（旧ホスト。上流で停止済みのため予備のみ）のいずれか、`kiroCliVersion` の既定値は `3.10.2` です。認証情報ファイルには任意で `provider`（`social`、`builder_id`、`idc`、`api_key`）、`profileArn`、アカウント単位の `endpoint`（値は同じ、全体設定を上書き）を指定できます。

- `logCapacity`：リアルタイムログのリングバッファ件数、`>0` でログキャプチャを有効化（管理パネルのログページで再生/SSE）、`0` で無効化（ログエンドポイントは 503 を返却）；既定 `5000`。
- `kiroVersion`/`systemVersion`/`nodeVersion`：上流リクエストで使用するクライアントのバージョン番号、設定から注入。

---

## ⚠ 重要な注意事項

1. **外部デプロイでは必ず `API_KEY` と `ADMIN_API_KEY` を設定**：`API_KEY` が空で、かつ API-KEY を 1 件も作成していない間はプロトコルエンドポイントがオープンアクセスになります（起動時に警告）；`adminApiKey`/`apiKey` のどちらも未設定なら `/api/admin/*` も同様にオープンで、認証情報・API-KEY・認証設定を誰にでも書き換えられてしまいます。`/admin`・`/user` パネル本体は常に認証されません（本当のゲートはその `/api/**` インターフェース側にあります）；ベアメタルデプロイでは `HOST=0.0.0.0` の変更に注意してください。

2. **利用可能なモデルはアカウントのサブスクリプション階層に依存**：無料階層（KIRO FREE）は通常 `claude-sonnet-4.5` のみを許可；アカウントがモデルに対応していない場合は別のアカウントで再試行し、すべて非対応のときだけ `400` を返します。アカウントの状態には影響しません。

3. **トークン自己修復**：トークン期限切れ時に自動でメモリ内リフレッシュし `credentials.json` にアトミックに書き込みます。永久に無効化されるのは認証情報が本当に失効した場合だけです。スロットリングなどの一時的な失敗はクールダウン後に自動で復帰し、枠切れや上流に停止されたアカウントは使用を停止します。

4. **ストリーミング出力**：4 種類のプロトコルすべてがストリーミングに対応；`stream:false` の場合、サービスは内部でイベントストリームをデコードし、収集完了後に完全な JSON を一括返却します。アップストリームのエラーやストリーム途中の伝送中断が起きた場合は、そのプロトコル規範のエラーイベント（Anthropic `error` / OpenAI エラー chunk（`[DONE]` は付けない）/ Responses `response.failed` / Gemini エラーブロック）でストリームを終端し、**正常完了として報告することはありません**；`max_tokens` 到達やコンテキスト枯渇による切り詰めも、非ストリーミングと同じ切り詰め理由（`max_tokens` / `length` / `MAX_TOKENS` / `incomplete`）で報告します。

5. **ネットワーク環境**：デプロイサーバーから `*.kiro.dev`（既定の接続先）と `*.amazonaws.com` にアクセスできる必要があります。対話型ログインでは `*.awsapps.com` も使用します。

---

## 🗂 プロジェクト構成

```
kiro2api/
├── src/
│   ├── main.rs / cli.rs / lib.rs   # エントリ、CLI、ライブラリルート
│   ├── config.rs                   # 設定（env > config.json > 既定）
│   ├── http.rs                     # 送出 HTTP クライアント（タイムアウト上限）
│   ├── logcap.rs                   # リアルタイムログのリングバッファ + SSE ブロードキャスト
│   ├── server/                     # axum ルート組み立て、統一認証ゲート
│   ├── protocol/                   # 4 プロトコルアダプター
│   │   ├── anthropic/              #   Anthropic Messages（ハブ母形式 + relay カーネル）
│   │   ├── openai/                 #   OpenAI Chat Completions
│   │   ├── responses/              #   OpenAI Responses
│   │   └── gemini/                 #   Gemini ネイティブ v1beta
│   ├── kiro/                       # Kiro データプレーン
│   │   ├── pool.rs                 #   アカウントプール（負荷分散 + 失敗分類 + クールダウン）
│   │   ├── provider.rs             #   アップストリーム送出（エンドポイントは設定で選択）
│   │   ├── convert.rs              #   モデルマッピング + リクエスト/レスポンス変換
│   │   ├── ensure_fresh.rs / refresh.rs  # トークンのシングルフライトリフレッシュ
│   │   ├── eventstream/            #   AWS eventstream フレームデコード
│   │   └── login/                  #   Builder ID / IAM SSO / 社交ログインフロー
│   ├── admin/                      # /api/admin/* 管理インターフェース
│   ├── user/                       # /api/user/* ユーザーインターフェース
│   ├── apikey/                     # API-KEY 保存と検証
│   ├── balance/                    # 残高キャッシュ（TTL）
│   ├── stats/                      # 使用量/失敗/レート制限統計 + 料金
│   ├── models_cache/               # 動的モデルリストキャッシュ
│   └── webui/                      # rust-embed 静的パネルサービス（admin-ui-v2/、user-ui/dist）
├── admin-ui-v2/                    # 静的管理パネル（HTML/CSS/JS、コンパイル時に埋め込み）
├── user-ui/                        # ユーザーパネル（ビルド成果物を埋め込み）
├── data/                           # 永続化データ（Docker ボリュームマウント）
│   ├── config.json                 #   実行設定
│   └── credentials.json            #   Kiro アカウント認証情報
├── docs/                           # 5 言語ドキュメント（README/USAGE/DEPLOY/API/SPONSORS）
├── Dockerfile                      # マルチステージビルド（マルチアーキテクチャ、非 root）
├── docker-compose.yml              # オーケストレーション設定
├── Cargo.toml / Cargo.lock
└── .env.example
```

---

## 🗺 ロードマップ

- [x] 4 プロトコルフロントエンド（OpenAI / Anthropic / OpenAI-Responses / Gemini）
- [x] Anthropic Messages ハブ母形式 + 統一中継カーネル
- [x] ストリーミング（SSE）+ 関数呼び出しの真の透過 + 画像マルチモーダル
- [x] Kiro アカウントプール（複数アカウントのスケジューリング、失敗時のクールダウン、負荷分散）
- [x] トークンのシングルフライト自動リフレッシュ + アトミック書き込み
- [x] 失敗時の再試行（バックオフ後に別のアカウントへ切り替え）
- [x] body-aware 失敗分類（認証情報の失効は永久無効化、一時的な失敗はクールダウン後に復帰、枠切れは使用停止）
- [x] 統一認証ゲート（Bearer / x-api-key / x-goog-api-key / ?api_key= / ?token= / ?key= の 6 チャネル）
- [x] Web 管理パネル（認証情報/ログイン/API-KEY/使用量/ログ/残高/設定）
- [x] ユーザーパネル（保有者が自身の API-KEY でログイン）
- [x] 3 種類の対話型ログインフロー（Builder ID / IAM SSO / 社交トークン）
- [x] 日次/アカウント別使用量統計（クライアント IP とアカウントラベルを含む）
- [x] リアルタイムログ（SSE）+ 残高キャッシュ + 動的モデルリスト
- [x] 統合例（プロトコル×言語のコピー可能なスニペット）
- [x] サービス再起動 + バージョン更新チェック（GitHub Release との比較）
- [x] Docker マルチアーキテクチャ（amd64/arm64）配布 + CI
- [ ] `/admin`・`/user` パネル本体の認証
- [ ] GitHub Actions 自動ビルドとイメージ公開

---

## ☕ サポート & 貢献

役に立ちましたか？作者にコーヒーをおごるか、WeChat グループに参加してサポートを受けてください。QR コードは管理パネルのダッシュボードにあります。詳細は [SPONSORS.md](SPONSORS.md) をご覧ください。

kiro2api は主に個人によってメンテナンスされています。コード、ドキュメント、修正、PR による参加を歓迎します。

**貢献の手順：**

1. このリポジトリをフォーク
2. ブランチを作成 `git checkout -b feature/your-feature`
3. コードをコミット `git commit -m "feat: add something"`
4. プッシュして Pull Request を作成

---

## 🙏 謝辞

[Issues](https://github.com/xwteam/kiro2api/issues) でバグの再現、ログ、互換性フィードバック、機能提案を提出してくださったすべてのユーザーに感謝します。これらのフィードバックが、アカウントプール、トークン自己修復、失敗時の再試行、マルチプロトコル互換、Web パネルなどのコア機能の反復を直接推進しました。

---

## ⭐ Star History

<a href="https://star-history.com/#xwteam/kiro2api&Date">
 <picture>
   <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/chart?repos=xwteam/kiro2api&type=date&theme=dark&legend=top-left" />
   <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/chart?repos=xwteam/kiro2api&type=date&legend=top-left" />
   <img alt="Star History Chart" src="https://api.star-history.com/chart?repos=xwteam/kiro2api&type=date&legend=top-left" />
 </picture>
</a>

---

## 📄 ライセンス

このプロジェクトは [MIT ライセンス](../../LICENSE) を使用しています：

- **許可**：個人学習、研究、自己ホスト型デプロイ、二次開発
- **要求**：著作権とライセンス表示の保持

このプロジェクトは Amazon / AWS / Kiro と無関係です。ユーザーはすべてのリスクを負い、関連する利用規約に準拠する必要があります。

---

<div align="center">
  <sub>Built with Rust + axum + tokio | Powered by Kiro (CodeWhisperer)</sub>
</div>
