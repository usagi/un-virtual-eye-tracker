# P2.3 運転席と保持中の調整

開発用の apps/native に限定。Web 版の既定動作、配布物、設定保存は変更しない。操作を戻すには起動時の値に復元するか、保存せず終了する。標準値へのリセットは起動時への復元と区別する。

首・目の入力角と視点出力を並べる。未受信とゼロを区別し、正面復帰は短時間表示する。計測中は調整を止める。旋回中に調整できるのは感度、保持、上下の遊び。開始・解除条件などを変える操作は正面に戻ってから行う。アプリケーション側も変更前後を照合し、同じ旋回規則での調整だけ保持状態を引き継ぐ。

## 比較の読み方

左は現行 Svelte を Edge で描画したもの（IPC は再生用）、右は UNUIT の実ビューをオフスクリーン描画したもの。元画像は 1440×960 と 1000×640。比較映像は余白を調整し 12 fps に揃えた。カメラ、実ゲーム、実際の描画遅延の評価は含まない。送信停止中の出力値は内部の計算値。

- 通常編 12 秒。60 Hz の合成入力を同一の変換結果で比較。約 1.3 秒で目だけ移動、4.7 秒で右保持、6.3 秒で復帰、9.8 秒で左保持。右保持では首 +22°、目 −24°、出力 +56.3%。
- 調整編 6 秒。合成 VMC をローカル UDP で受け、旧処理と新処理を別々に通す。平滑化なし。首を 35° から開始閾値 24° 未満の 23° に戻して保持し、3 秒で感度を 100% から 110% へ変更。旧処理では約 32% から 0%、新処理では約 35% で保持。正面で両方 0%。Web の矢印キー 10 回と運転席の +10 を一つの変更として比較。操作時間の比較ではない。
- 実ウィンドウの二重起動防止と終了・ポート解放は別途 window_probe.py で確認。起動条件は [P2.2](p2-native-lifecycle.md) を参照。

## 再現

Windows 開発環境、リポジトリ直下から専用の PowerShell で実行。既存の Edge、Playwright、Python と Pillow、FFmpeg を使う。出力は受入確認用。連番 PNG は動画化後に代表フレームを残して整理できる。

```powershell
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$env:CARGO_TARGET_DIR="$PWD/target"
$env:CARGO_BUILD_JOBS=2
$out="$PWD/target/review/output/p23"
New-Item -ItemType Directory -Force $out | Out-Null
$env:UNVET_COMPARE="$out"
$env:UNVET_ADJUST="$out/adjust"
$env:UNVET_PROBE_PNG="$out/native.png"
cargo test --manifest-path apps/native/Cargo.toml --offline -- --test-threads=1 --nocapture
Push-Location apps/desktop
try {
  $env:UNVET_PLAYWRIGHT="$HOME/tmp/usagi.network/node_modules/playwright"
  node p2-review.mjs cockpit
  node p2-review.mjs adjust
} finally { Pop-Location }
$ff=(Get-ChildItem "$HOME/app/ffmpeg-*/bin/ffmpeg.exe" | Select-Object -First 1).FullName
python apps/native/compare_video.py "$ff" target/review/output/p23
python apps/native/compare_video.py "$ff" target/review/output/p23/adjust
```
