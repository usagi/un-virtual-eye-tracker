# UNVET ネイティブ版の UNPM 同梱配布

Windows x64 の製品版番号は apps/native/Cargo.toml が正本。apps/native/Cargo.lock と apps/native/README.md の版も合わせる。ビルドメタデータ付きの版は配布不可。Web 版の既存の版番号と過去の配布物は変更しない。

## UNUIT と MIT テーマ

crates.io の un-artdesign-theme 0.4.0 を使用する。python -B apps/native/prepare_theme.py で依存元・版・チェックサムを確認し、梱包時に MIT 本文も照合する。

両 Cargo.lock の UNUIT は crates.io 版を使う。版は apps/native/package.py の TOOLKIT_VERSIONS に固定する。ネイティブは直接4件と推移依存 unuit-line、旧デスクトップのオーバーレイは unuit-d2d と unuit。apps/native/LICENSE.unuit は原表示の独立コピー。梱包時はライセンス一覧の5件と照合し、同梱 UNPM の別版の権利表示は独立して維持する。旧 vendor は履歴・既存の Web 資産用に保全する。戻す場合は移行前のマニフェスト、両ロック、テーマ参照、梱包・監査スクリプトを同じ世代で復元する。

## 入力

- Rust MSVC、Python 3.11 以上、extrude-licenses 2.2.0 を使う。ルートと apps/native の Cargo.lock、vendor の原表示・ハッシュ一覧を含めてビルドする。
- UNPM 担当が提供した同一版の un-packagemanager.exe と UNPM-NOTICES.md だけを入力フォルダー直下に置く。apps/native/unpm.json の版・両 SHA-256 を担当者と照合する。入力に合わせて検証値を自動更新しない。
- 旧 Web 版専用の unvet_desktop_lib.dll は含めない。通常の9ファイル、UNPM、un-package.json の計11ファイル。UNPM の権利表示はステージの THIRD_PARTY_NOTICES.md にまとめる。

## ローカル手順

製品ルートから以下を実行する。環境変数 UNPM_INPUT は入力フォルダー、EXTRUDE はスキャナー実行ファイルのパス。出力先に同名の候補があれば停止する。

```powershell
cargo fetch --locked
cargo fetch --locked --manifest-path apps/native/Cargo.toml
python -X utf8 -B apps/native/managed.py --bundle $env:UNPM_INPUT --extrude $env:EXTRUDE --output-dir target/native-package
```

managed.py は入力を先に照合し、一時ステージで package.py と xtask pack-native を実行する。後者単独は低水準の組立用。マニフェストの全項目とZIP内の全バイトを検証してから出力する。ユーザー設定の読み込み、公開、タグ作成は行わない。

## CI と公開前確認

公開 CI も製品と同じテーマで試験する。UNPM の入力は指定の実行 ID があればその成果物を使い、未指定なら公式 ZIP を取得して固定ハッシュを照合する。GitHub 上ではネイティブ ZIP を生成しない。

公式版は承認後、外部から GitHub のイベントを受け取らない専用 Windows x64 環境で処理する。ジョブの外で承認済みコミットを照合し、依存キャッシュとツールを事前準備する。空の使い捨てチェックアウトと専用 CARGO_HOME、読み取り専用の入力を用い、ネットワークと共有キャッシュを遮断してから、次を実行する。公開 PR やその成果物を実行しない。

    python -B -X utf8 apps/native/ci/official.py --revision $env:APPROVED_SHA --bundle $env:UNPM_INPUT --extrude $env:EXTRUDE

承認 SHA は独立した管理元から渡す。同一チェックアウト内のスクリプトだけを信頼の根拠にしない。Cargo のオフライン指定は OS の通信遮断を代替しない。監査合格後の target/native-package 内の ZIP と SHA256SUMS だけを内部確認へ引き渡す。失敗時の出力、ソース、target、ログ、キャッシュは持ち出さず、専用環境を破棄する。配布許諾と公開操作は別途判断する。

候補ごとに隔離した新規フォルダーで新規導入、同梱 UNPM による更新・復帰、設定バイト保持と全ファイル照合、使用中 DLL・破損拒否を試す。安定版チャネルではプレリリースを自動選択しない。ローカル試験用の releases.json を公開しない。配布直前に権利表示、版予約とタグ、配布予定 ZIP の SHA-256 を再照合し、再ビルドで変化した場合はその ZIP を再受入する。

## R1 から正式版まで

1. [UNPM 2.10.0 Windows x64](https://github.com/usagi/un-packagemanager/releases/download/2.10.0/un-packagemanager-2.10.0-windows-x86_64.zip) の ZIP の SHA-256 は 46c800ff33f24151ac3ddf518a77950ea0060b42e5c9739fc1aa02c93d44afac。公開前の同版候補は使用しない。本体は 2.10.0、crates.io の部品は un-packagemanager 2.3.0 と unpm-build 2.1.1 に固定する。apps/native/unpm.json の version、sdk_version、build_version は別々に照合する。apps/native/release_check.py --prepare ZIP --destination 新規入力先 で同梱2件を照合する。
2. python -B -X utf8 apps/native/test_release_check.py と python -B -X utf8 apps/native/release_check.py を実行する。梱包後は後者に --package ZIPファイル名 を追加する。配布用 ZIP を再生成し権利表示・ハッシュ・実窓・更新・復旧を再照合する。旧 Web 版経路も別に検証する。2.1.0 からの同一フォルダー更新では旧 DLL の残留による次回更新拒否を必ず検査する。
3. 承認済みソースで Prepare UNPM input に公開元 owner/repository、タグ、正確な ZIP 名を指定する。EXE と UNPM-NOTICES.md の両方が一つの ZIP に各1件必要。上流の構成が異なる場合は入力工程を見直す。実行元、コミット、成功と成果物を確認し、その run ID を Release Package の手動 native で先行検証する。タグ用の変数にも同じ ID を固定し、成果物の期限を確認する。
4. クリーンな環境で版とタグ、最終 ZIP と SHA256SUMS を照合。隔離受入では未保存編集からの中止、DLL 使用中の失敗、再起動も含める。docs/releases/2.2.0 の画像と移行案内は、Release 本文では確定タグの絶対 URL に変換して確認する。
5. タグ・下書き・公開は別途承認後。公開前に immutable 設定を再確認、公開後は API の immutable、サイズ、SHA-256 と再取得した ZIP を照合する。不具合時は同じ版を差し替えず別版とする。

## 2.1.0 からの移行受入

Windows で旧配布 ZIP を release-packages/unvet-2.1.0.zip に保全し、UNPM 担当から受領した rehearsal 専用ツールと検査済みの ZIP を指定する。試験用ツールは配布物に入れない。

    python -B -X utf8 apps/native/test_migrate_210.py $env:UNPM_REHEARSAL_PACK $env:UNVET_ZIP

正常移行、設定未作成、旧10件の退避後と新4件の配置後の失敗と再試行、DLL使用中、未知のDLL、旧配布物の欠落、既存の退避、破損ZIPを検査する。空の .unpm.lock は管理用。設定・追加ファイルは全バイト一致、旧10件は .unpm-backup-2.1.0 で照合。

## 中断復旧の受入

    python -B -X utf8 apps/native/test_interrupted_update.py $env:UNPM_REHEARSAL_PACK $env:UNVET_ZIP $env:UNVET_PRIOR_ZIP

試験専用の停止機能を備えた UNPM CLI、検証対象 ZIP、更新元 ZIP の順で指定する。CLI は ZIP の外から実行する。隔離した LOCALAPPDATA で更新中と復元中の子プロセスを停止し、確定前は旧版、確定後は新版、設定と追加ファイルは元のままかを照合する。破損した記録や未知の内容は推測で上書きしない。物理媒体の故障や電源断による書き込み消失には別途検証が必要。

未登録の配置でも単独版 UNPM の起動だけで復旧できることを確認する。UNVET は .unpm-transaction がある間、またはその有無を確認できない場合に GUI・CLI の起動を止める。配布用の単独版と同梱版は同一の復旧対応版で固定し直し、試験版と混在させない。

本番と試験版は分離する。実窓は隔離したプロファイルで取消・使用中拒否・再選択・移行・ライブラリ登録・起動・アプリ情報からの同梱版起動を確認。公開後は単独版の安定版経路を再確認する。

## ネイティブ版の言語確認

日英の文言は `apps/native/src/messages.rs` の同じメッセージ ID に対で登録する。名前付き引数は両言語で一致させる。UNUIT Field 1.2.0 の i18n で解決し、言語切替時には状態から表示文を組み立て直す。受信元名、利用者の入力、外部エラー原文は翻訳しない。自動選択時に対応する言語がなければ日本語を使用する。

配布前に `apps/native/src/edit_tests.rs` の言語切替と正面合わせの表示試験を実行する。編集中の値・履歴・補正値を維持し、英語と日本語の両方で通知を照合する。従来の画面は従来の辞書を使う。通知文を意図して変える場合は両方の文言を確認する。

## 掲載資料と分散カタログ

公開前にリポジトリ直下で次を実行する。PowerShell 7.4 以降ならリダイレクト先の UTF-8 バイト列を維持できる。

```powershell
python -B -X utf8 apps/native/ci/release_media.py > target/github-release.md
if ($LASTEXITCODE) { throw 'release media' }
unpm-catalog check usagi/un-virtual-eye-tracker . $zip
```

生成本文はタグ固定の画像と案内を参照する。タグ公開前はローカルの対応ファイルを確認し、公開後に画像を再確認する。カタログの files は製品9件。UNPM と管理情報は自動追加される。配布・画像利用が承認されたら、既定ブランチにカタログと画像をそろえ、公開版 ZIP の再取得照合後に既存トピックを保ったまま unpm を追加する。検索結果の版・起動先・画像を確認する。GitHub Social Preview は docs/images/ogp.png を別途設定する。
