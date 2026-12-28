# UNVET ネイティブ版　入出力の編集から単体起動まで

Windows x64 の非公開試用版。運転席の機能は [通常合成](p33-standard.md) と [ドライビング](p32-driving.md) を参照。両方とも数値を直接選んで整数で入力できる。調整中の姿勢によっては変更できない項目がある。

## 変更の反映

| 操作 | 反映する時点 |
|---|---|
| 首と目の配分、ドライビング、方向別の範囲、平滑化、反転、飛び値の除去、相対出力の調整 | 確定後すぐ試せる。保存前は全変更を取消で復元 |
| UNMF/Z のトピック・キー・接続先、VMC 受信ポート、iFacialMocap UDP/TCP のホスト・ポート | すべて保存した後の再起動。接続中の入力を別表示 |
| VMC 転送、出力先の制限、出力方式 | 同じく保存後の再起動。送信停止中でも転送は独立して動く |
| 診断・状態履歴 | 現在の状態と、この起動中の変化を最大32件表示。ディスクへの常時記録なし |
| アプリ情報 | 版、権利表示、手動での UNPM 呼出し。非管理版には UNPM 実行物を含めない |

## 起動・互換

- ネイティブ単体 ZIP の unvet-desktop.exe は引数なしで自分の config/unvet.toml を使う。初回は設定がなくても起動できる。旧版は送信開始前に上下反転の維持か変更を確認する。キャンセルで終了。未来の版や壊れた設定は上書きしない。
- 明示保存を採用。送信は停止から開始し、Web 側の自動保存設定や起動時送信の値を勝手に変更しない。既存のキーは引き継ぐが、送信許可のホットキーはゲームまたは UNVET 前面で作用する。Web の全域クラッチとは作用範囲が異なる。文字編集中はホットキーを抑止する。
- 旧 WebView のブラウザー内保存領域は読まない。併存版の切替経路は [P3.0](p3-startup.md) を維持。単体 ZIP 内から Web には切り替えられない。復帰は退避済みの旧フォルダーを元の場所へ戻す。Web ソース・従来の配布ジョブの廃止や正式版への切替は今回行わない。

## 再現

- apps/native は製品内に UNUIT の依存を固定した独立 Cargo ワークスペース。製品ルートで cargo test --manifest-path apps/native/Cargo.toml --locked --bin unvet-native -- --test-threads=1 を実行。UNVET_IO_SHOTS と UNVET_P33_SHOTS に既存ディレクトリを指定すると日英・3テーマの画面と通常合成の描画を出力する。
- 追加の direct_unm には UNVET_UNM_PUBLISHER で UNMotion の隔離送信試験用プログラムを指定する。今回の試験は target/review/output/p31/publisher.rs から再生成し --include-ignored を使用。カメラ、ゲーム、実際の互換登録は使用しない。
- Windows x64、Python 3.11 以上。python -B apps/native/package.py --extrude <extrude-licenses 2.2.0 の実行ファイル> <新規 ZIP> で単体版を作成。target/review/unpm を再利用。Web UI の作成工程は不要。UNUIT はスナップショットの SHA256SUMS を照合。依存の表示は実行時依存との照合に加え、同梱の補足資料および定型の Apache-2.0、BSL-1.0 本文で補完。正式配布判断に先立ち権利表示は別途監査する。
- 今回の比較記録は target/review/output/p34/index.html。画面は試験状態を実際の描画器に入力。実窓の確認は host.py と legacy.py を使用し、隔離デスクトップで実施。pair.py は手元の固定済み UNMotion 3実行物とビルド情報、最適化 DLL、1.4.0 のモデル・OpenCV・ブランド画像を使用。実行物と DLL の識別には hashes.txt を参照。UNMotion Supervisor は WebView2 のまま。
