# UNVET ネイティブ移行と2アプリβの判定表

2026-12-19、Windows x64。UNVET main 0bf4fbe 上の未コミット開発版。Web は現行 Svelte/Tauri ソース、ネイティブは apps/native の P2.7 表記にキー表示と診断を加えたもの。既存 RC の ZIP、公開 2.1.0 とも別。今回はソース、既存の実機記録・配布物を照合。Web 全操作の再試験や性能比較は未実施。

## 現時点の判断

運転中の操作は採用。単体で初回導入、既存版更新、障害復旧まで行える段階には達していない。次はネイティブ画面から直接起動でき、必要なら同じ設定で Web に戻れる経路を優先する。ネイティブへの全面置換は後述の全項目を満たしてから判断する。

### Web の操作との対応

[Web 登録箇所](../apps/desktop/src-tauri/src/lib.rs) の35件を下表に各1回記載。IPC の数は機能数や完成率を表さない。UI 固有のログ、案内、ウィンドウ動作は別に点検する。共通の [ランタイム](../crates/application/src/lib.rs) が設定を読み込めても画面から変更できるとは限らない。

| Web の入口・操作 | ネイティブでできること・不足 | 対応する Web コマンド |
|---|---|---|
| Live & Tune | 入力、首・目・出力、保持、復帰、停止理由、送信許可、一時停止を表示・操作。詳細エラー、時系列ログ、復旧案内は不足 | `get_runtime_snapshot` `set_output_enabled` `set_paused` |
| 正面合わせ | 自動・詳細、適用・取消・復元、ゲーム上の表示あり。旧再計測との結果・設定別挙動を確認 | `guide_action` `request_recalibration` |
| 送信クラッチ | トグルと押下中、競合警告、候補あり。Web のグローバル登録と、前面限定の送信許可切替は作用範囲・状態が異なる。既存キーの復元、許可とクラッチの分離が課題 | `set_output_clutch` `set_output_clutch_hotkey` `set_output_clutch_hotkey_mode` |
| 首と目 | ドライビング6項目と視線補助、通常合成への切替あり。通常合成の5プリセット、首・目×左右・上下の4ゲインと4反転の編集は未移植 | `set_blend` |
| 入力 | 設定から受信、方式と状態を表示。UNMF/Z 接続先・キー・3種のトピック、VMC ポート、iFacialMocap UDP/TCP への切替 UI がない | `set_input_source` `set_vmc_osc_port` `set_unmf_z_key` `set_unmf_z_topic_mode` `set_unmf_z_connect` |
| VMC 転送 | 既存設定で動き得る。送信許可OFFとは独立。対象と有効状態の確認・変更が必要 | `set_vmc_osc_passthrough_enabled` `set_vmc_osc_passthrough_mode` `set_vmc_osc_passthrough_targets` |
| 出力 | ETS2/ATS、同相対、マウス、キーボード、タッチの表示あり。方式変更、軸範囲・反転、平滑化、飛び値除去の調整なし | `set_output_backend` `set_output_axis_ranges` `set_output_axis_inversion` `set_output_easing` `set_spike_rejection_enabled` |
| 相対出力 | 角速度、累積リセット、自動復帰の編集なし | `set_ets2_relative_angular_velocity` `set_ets2_relative_accumulation_reset` `set_ets2_relative_auto_return_angular_velocity` |
| Output Filter | 前面待ちを表示。動作中のプロセスから選択、手入力、許可リストの編集なし | `list_running_processes` `set_output_send_filter` |
| 移行と保存 | 現行 TOML の選択中マッピング、キー、外観、言語の明示保存と取消。旧版は拒否、起動時送信・セッション自動保存は強制OFF。未保存終了の確認なし | `resolve_v2_pitch_migration` `set_persist_session_settings` |
| Settings | 日英・自動、3テーマ・System の切替あり。Web の localStorage、既読状態、明示選択との整合、翻訳の網羅が未確認 | `get_app_settings` `sync_app_settings` `i18n_get_svelte_bundle` `i18n_available_locales` `i18n_resolve_default_locale` |
| About・更新 | 開発用 --licenses あり。画面からの版・権利表示、UNPM 起動、更新後の復帰は未接続 | `package_manager` |

実装参照は [Web](../apps/desktop/src/App.svelte)、[通常合成](../apps/desktop/src/lib/BlendPanel.svelte)、[起動と状態](../apps/native/src/main.rs)、[運転席](../apps/native/src/cockpit.rs)、[保存](../apps/native/src/profile.rs)、[キー](../apps/native/src/shortcut.rs)、[ウィンドウ](../apps/native/src/host.rs)。

## 優先順位と完了条件（提案）

1. **P0 起動・移行・復帰**。通常の unvet-desktop.exe を維持。明示引数なし、初回・旧設定・現行設定・破損・読み取り専用で確認。Web を既定に残し明示選択でネイティブを試す。次回起動で戻せるようにし、起動失敗時も復帰可能にする。ピッチ移行は1回だけ。未知項目、明示した空キー、既存の外観・言語、既読状態を暗黙に上書きしない。設定競合、未保存終了、保存失敗を明示する。
2. **P0 入出力と所有権**。実機試験の accept.py は UNM の HTTP 姿勢を [pose_relay](../apps/native/examples/pose_relay.rs) で再送し、TrackIR.exe も外から起動。NPClient は UNPM test.2。製品経路では通常の UNM から直接 UNMF/Z を受信し、接続先・受信元・送信先・許可条件・転送の現状と変更経路を用意。Web と相互に二重起動を防ぎ、互換登録、子の所有・終了、更新時のロック解放を隔離環境で検証。他者の TrackIR と登録を保護する。
3. **P0 操作の安全性**。起動・再接続・非アクティブ・押下中のフォーカス喪失・競合再発・終了で誤送信や二重出力なし。既存の全域クラッチ利用者に変更点と選択肢を出す。ETS2/ATS以外の出力先でも解除可能にする。実機で UNVET 前面の4キーを確認。先頭中立値の単発事象は入力時刻、出力ゲート、アイドル中立出力、書込IDを同時計測し、通常の無入力復帰と区別する。
4. **P1 セットβ前**。通常合成の独立調整とプリセット、接続失敗時の復旧案内、診断と版表示、日英・テーマ・小画面の主要経路を完成。1000×640論理サイズの下限を高DPI・タスクバー込みで確認。既存設定と新規導入の両方で運転席に到達し、切替後に元の操作へ戻れること。未移植の詳細設定は Web へ明示誘導し、同時起動させない。
5. **P1 正式版前**。上表の残る出力調整、転送、フィルター、詳細ログ、設定・移行案内を補完。Web に残す機能は代替経路を受入できた場合だけ併存版で出す。既存 WebView2 と最適化ネイティブを同一入力・同一状態で交互測定し、起動、CPU、メモリ、提示遅延中央値・P95、出力周期、最小化復帰を比較。実マウス、DPI移動、入力断・復帰、長時間、ETS2とATSの試験範囲を明示。UNPM 更新・復旧、ライセンス全文、配布物検査まで通す。
6. **P2 後続**。Web 廃止、改名、Linux でのゲーム固有統合は別判断。現行のパス、設定、操作を維持できる限りメジャー変更は前提にしない。

## UNVETユーザー向け Windows x64 セットβ

P0 とセットβ前の P1 完了後に非公開の1 ZIPを作る。既存の2アプリを使う人が普段の設定を保持する前提。アプリごとに UNMotion/ と UNVET/ を分け、各フォルダーの中身を対応する既存フォルダーへ展開。設定・個人プロファイル・専用BAT・診断・試験用リレー・研究用プローブを含めない。新規向けにはモデル等の必要資産を含むフル構成で別途クリーン展開試験。通常の EXE から開始し、顔入力有効時の首と目、無効時の首のみを確認する。

- UNM は tmp と un-next の版表示が異なる。既存β・配布済み版に対し、採用済み MediaPipe 最適化を含むツリー、実ファイル版、ビルド情報を照合して固定する。試験用の常用 Capturer をそのまま流用しない。
- UNVET は [xtask](../xtask/src/make_release_package.rs) が Web 版前提。ネイティブの外部相対パス依存を固定し、クリーンビルドと両 UI の起動を検査。互換 DLL と終了処理を同一候補一式で再確認する。
- 版別の新しい名前で作成し、旧βとRCを保持。SHA256、ファイル許可リスト、両製品の権利表示、更新方法、復帰方法、既知の制限を同梱。既存版の複製へ上書き、設定保全、直接接続、終了、旧版への復帰を検証してから手渡し可とする。公開・署名・配布は別判断。

## 証跡

- [Web基準](p2-web-baseline.md)、[寿命と排他](p2-native-lifecycle.md)、[操作](p2-controls.md)、[キー](p2-hotkeys.md)。ローカル記録は target/review/output/p28 と p24/drive。隔離実機の unvet-native.exe SHA256 は 0C7B87B93EE1D67B5E143149312A59D31AFC7DD363A8F1B0F9DBF1556E434964。
- 23件再試験合格。先頭中立値1件の後、追加15サイクル再現なし。UNVET_INPUT_TRACE=1 の実機ログは ETS2 前面の4操作と描画を記録。UNVET 前面では結果と描画のみで4キー受付は未確認。Web との性能優劣は未判定。
