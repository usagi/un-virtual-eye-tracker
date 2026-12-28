# UNVET P2.0 / P2.1 比較基準

対象は 2.2.0-rc.1 表記の開発ツリー。受入済み配布物とは区別する。P1 の入力再生から実入力へ進む前に、Web と次のネイティブ画面で同じ状態・操作を比較する。

## 分離と変更禁止点

- crates/application が RuntimeState、入力・変換・出力ループ、スナップショット、設定処理、クラッチ、正面合わせの状態遷移を所有。Tauri / Wry 依存なし。UI は同一プロセス内の同一状態に命令を渡す。Windows の表示は guide::Feedback、言語は関数で注入する。
- Desktop は IPC、ホットキー登録、翻訳、オーバーレイ、TrackIR 互換の登録と子の終了、UNPM 起動を担当。分離前後で generate_handler の登録順を含む35項目が一致。lib.rs と guide.rs のコマンド32件の名前と引数名を照合。実 IPC 全経路の試験は別途必要。
- Web 側の unvet.appearance.v1、案内の既読状態、TOML の優先関係を保つ。新 UI がブラウザ保存値を読めない場合も勝手に初期値を書き込まない。起動しただけで移行しない。旧設定でピッチの移行判断を一度だけ行い、セッション保存オフ時の一時変更を混入させない。
- 次工程では常駐ループの停止要求と join、入力・出力・ショートカット・互換プロセスの単一所有を先に検証する。現状はプロセス寿命のループ。両 UI の同時起動で比較しない。

## 再現

Windows、開発ツリー直下、既存の依存と Edge、Playwright を使用。UNVET_PLAYWRIGHT はローカルに解決できない場合のみ既存モジュールの絶対パスを指定。before と after は記録先の名前。再実行時は同名の記録を上書きする。

~~~powershell
$env:CARGO_TARGET_DIR="$PWD/target"
$env:UNVET_SKIP_FRONTEND_BUILD='1'
$env:CI='true'
$env:CARGO_BUILD_JOBS=2
cargo test --offline -p unvet-desktop -p unvet-application -p unvet-config -p unvet-core --lib --test web_contract -- --test-threads=1
cargo test --offline -p unvet-application --test web_contract
Push-Location apps/desktop
npm.cmd run check
node p2-review.mjs before
node p2-review.mjs after
Pop-Location
~~~

Rust は分離前後共通71件、隔離デスクトップ1件と追加契約3件を含め分離後75件合格。追加分は時刻を固定した分離前の初期 JSON、旧設定・未知テーマ・不正ポート・移行の一回性、クラッチ2方式と一時設定の非保存。単独実行でも3件合格。Svelte / TS はエラー・警告なし。

## 操作と計測

Vite メモリビルド、実 Svelte、既存の模擬 IPC、Edge 159.0.4402.55 headless、1440×960、ja-JP、暗色、時計固定。外部通信なし。画像条件統一後の同一フロントエンドの反復2組。Rust 分離による性能差は推定しない。

| 比較項目 | before | after |
|---|---:|---:|
| ナビ表示後の2回目の描画コールバックまで、ページ開始からの中央値（各3回） | 1329 ms | 1361 ms |
| フォーカス・Enter・選択確認・描画2回の中央値（各15操作、初期選択を含む） | 46 ms | 46 ms |
| 設定画面 DOM 要素数 | 163 | 163 |

自動操作の往復時間を含む。5画面の RGB と本文は一致。調整後の driving.png は (890,735) の B が87→86のみ。証跡は target/review/output/p2 に P2 受入まで保管。

| 現行の入口 | 自動検査 | 次の同等性確認 |
|---|---|---|
| Live & Tune | Enter と選択表示 | 首・目・出力の方向、保持、途絶、正面合わせの採用と取消 |
| Input / Output | 同上 | UNMF/Z、VMC、iFacialMocap、各送信先、接続失敗と復帰 |
| Output Filter | 同上 | 前面一致・不一致、手入力、許可リスト、クラッチとの組合せ |
| 首と目 | 同上、ドライビング感度100→101を再取得後も保持、通常の合成→首のみ | 連続ドラッグ、入力途絶時の編集中値維持、実ゲームでの復帰 |
| Settings | Enter と選択表示 | 日英、明暗、既存の選択、既読、再起動後の保存 |

次回は実 WebView2 とネイティブを同一最適化・同一再生列で交互に測る。起動から操作可能まで、更新から提示までの中央値と95百分位、プロセスツリー合計のCPU秒/秒・メモリ、最小化時の描画回数、出力周期の欠落を別々に記録。実マウス、DPI境界移動、キーボード巡回、最小化復帰、手元のETS2での受入を残す。

## UI案

日常は視点モニターと調整を隣接。上部に入力、前面条件、実際の送信状態と次にできる操作を固定。出力許可と実送信を区別し、停止理由を示す。既存5入口は維持し運転用の概要を任意で選べるようにする。試作の数値は説明用。実送信の成功を観測できない場合はゲームへの反映済みと表示しない。

表示名を UNVET に揃え、unvet-desktop.exe と unvet-cli.exe、互換用の TrackIR.exe と NPClient*.dll は維持する案を優先。起動経路、更新と既存の参照を壊す改名は見送る。初期は既存Webを既定とし、ネイティブを試した後は次回起動でWebに戻せる経路を用意する。切替機能は未実装。
