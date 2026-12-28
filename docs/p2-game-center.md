# P2.5 / P2.6 ゲーム画面での正面合わせ

UNVET ネイティブ開発版の Windows ホストが対象。Web 版の手順と設定形式は維持する。

1. 初回に入力を確認し、送信する場合は「送信を許可」。正面合わせ自体は送信許可を変更しない。
2. 停車中に ETS2 または ATS を前面にして Ctrl+Shift+R を押して離す。既存の runtime.hotkey_recalibrate を読む。Ctrl、Shift、Alt と英数字または F1〜F24 に対応。修飾なしはファンクションキーのみ。ゲームにもキーは届く。
3. 中央の十字を見る。準備2秒、計測は最長3秒。4標本以上かつ350ms以上の安定を確認したら「正面を適用しました」を約1.65秒表示する。入力不足なら以前の正面を維持し、同じキーで再試行できる。キーで始めた場合は開始元の前面喪失を検知したら中止し、適用直前にも確認する。
4. 必要な場合のみ UNVET で「前の正面に戻す」。自動適用はセッション内に限定。キーボードが使えない場合は「自動で正面合わせ」、手動で確認したい場合は「詳細な計測」から「この正面を使う」。

通常デスクトップを操作せずに検証する手順。先に既存の UNVET が実行中でないことを確認する。

~~~powershell
$env:CARGO_TARGET_DIR="$PWD/target"
cargo test --offline --manifest-path apps/native/Cargo.toml -- --test-threads=1 --nocapture
cargo build --offline --manifest-path apps/native/Cargo.toml --bin unvet-native
python apps/native/window_probe.py target/debug/unvet-native.exe --edit
cargo test --offline -p unvet-application -p unvet-config -p xtask -- --test-threads=1
~~~

前面状態と押鍵は隔離試験で模擬。入力はループバックの VMC、出力は隔離バックエンド。実機では実キーでの起動、ゲーム側のキー競合、フルスクリーン時の表示、UNMF/Z での適用、ミラー保持と復帰を別に確認する。旧版へは開発ホストを終了して戻せる。アプリとドライバーの置換は不要。
