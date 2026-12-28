# UNVET P2.2　処理の単一所有と終了

開発専用。P2.0 / P2.1 の [Web 比較基準](p2-web-baseline.md) を継続する。通常の配布と既定ビルドは Web のまま。apps/native はローカルの独立ワークスペース。UNVET が ~/tmp/un-virtual-eye-tracker、UNUIT が ~/projects/un-uit にある構成で検査した。配布前に依存の固定と同梱可否の確認が必要。

## 所有と寿命

- Web とネイティブは共通の Session::acquire を最初に通す。Windows はログオンセッション単位の名前付きカーネルオブジェクト、Linux は実効 UID を含む抽象ソケット。旧実行物、CLI、他製品までは排他できない。
- Session を消費して Runtime を一つ開始。計算・入出力はそのワーカーに集約。画面の非表示中は画面側の更新だけを止める。ネイティブの可視時は33 ms、休止時120 ms間隔の状態取得で、表示内容に差があるときだけ再描画する。
- Web は Exit、ネイティブはイベントループ離脱時に stop。再呼出しと Drop は安全。待機をチャネルで解除し、出力ゲートが開いていた場合は中立化、受信・転送を終了し join。ホストが Runtime を破棄するまで排他を保持する。未送信のバックエンドには停止用の出力も送らない。
- iFacialMocap TCP 接続は試行ごとに2秒、iFacialMocap と UNMF/Z の連続読み出しは1回256件まで。DNS、Zenoh の接続・終了やドライバー処理に対する総終了時間の上限は保証しない。

## Windows 再現

PowerShell でリポジトリ直下から実行する。ほかの開発版デスクトップの起動中は排他で試験できない。通常の設定・ゲーム・レジストリを使用しない。

~~~powershell
$env:CARGO_TARGET_DIR="$PWD/target"
$env:CARGO_BUILD_JOBS=2
$env:CI='true'
$env:UNVET_SKIP_FRONTEND_BUILD='1'
New-Item -ItemType Directory -Force target/review/output/p2 | Out-Null
$env:UNVET_PROBE_PNG="$PWD/target/review/output/p2/native.png"
cargo build --offline --manifest-path apps/native/Cargo.toml
cargo test --offline --manifest-path apps/native/Cargo.toml -- --test-threads=1 --nocapture
python apps/native/window_probe.py target/debug/unvet-native.exe
cargo test --offline -p unvet-desktop -p unvet-application -p unvet-config -p unvet-core -p unvet-output -p unvet-output-ets2 -p unvet-input-unmf-z -p unvet-input-ifacialmocap -p unvet-input-vmc-osc --lib --test web_contract -- --test-threads=1
~~~

通常の開発ホストの --config は明示された現行版 TOML で実機入力・転送が始まり得る。出力は初期オフ、変更は今回限り。上の窓試験では --probe-vmc を使い localhost の VMC、転送禁止、専用 FreeTrack 領域に限定。模擬データは既知角度の OSC。実際の受信、変換、出力実装を通し、書き込み直後の data_id と yaw を別のマッピングビューから照合する。実ゲームによる受信確認は含まない。

## 結果

- Windows debug。既存と関連の Rust 検査107件、ネイティブ統合1件が合格。使用中のポート、起動直後の破棄、同一プロセス・別プロセスの排他、正面計測開始と Esc、送信許可、非表示からの復帰、明示停止と Drop を検査。
- 5回とも送信オフで書込なし。送信許可後は逐次6入力で6回連番の非中立出力、終了時に1回の中立出力。停止から解放まで28.6〜30.0 ms。250 ms超の無入力時は既存ETS2向けの中立更新がある。入力の集中時には最新値を採用するので一般の1入力1出力保証はない。
- 非表示の別デスクトップで実行物を3回起動。各回に重複起動拒否、WM_CLOSE、正常終了、同一ポート再取得、試験用 TOML 不変を確認。終了要求から再取得まで31〜32 ms。画像は同じ View を UNUIT の Raster へ描いた結果。
- 証跡は target/review/output/p2 に P2 受入まで保持。未確認は Web とネイティブ実行物の同時起動、実ゲーム、実機入力、Linux、低速ネットワーク、異常終了時の外部プロセス回収。
