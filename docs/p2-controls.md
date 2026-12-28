# UNVET P2.4 運転席の操作と保存

開発版のみ。UNArtDesign 1.2 と別案 M を参照。UNUIT の Screen、Raster、テーマを利用し、独自の入力ホストは unuit-desktop の window.rs を基にした。共通原本は変更していない。

- --config は従来どおり一時利用。--edit-profile の明示パスだけ保存可能。計測中は保存しない。閉じると未保存の変更を破棄。直前の保存値への取消と標準値の試用を分ける。
- スライダーの Tab 移動、矢印で 1、Shift と矢印または Page Up/Down で 10、Home/End で利用可能な端。視点保持中の開始と解除の条件は正面に戻ってから変更する。
- config_version 2 が対象。古いピッチ規約の移行は Web で先に確認する。元ファイルと異なる内容が保存直前に見えたら上書きしない。排他ロックを持たない外部エディタとの同時書込は保証しない。該当プロファイルの合成設定と明示変更したテーマ・言語のみ反映。送信許可や正面合わせを保存しない。WebView の localStorage は読まない。TOML の旧 dark / light 形式と未知値を保持。月蝕を選ぶと lunar-eclipse を使用。旧 Web の未知テーマ扱いには注意。
- 実機用の設定は隔離コピー。準備段階ではカメラ、ゲーム、TrackIR を起動しない。受入時は NPClient の参照先とハッシュを再確認する。UNPM 試験 DLL が登録中なら別条件として記録する。ETS2 を前面にした場合のみ送信、起動時は許可オフ。

## 比較再現

[P2.3](p2-cockpit.md) の再現手順で出力先末尾を p24 に変え、cargo test の前に次を設定する。ネイティブ操作動画は同じビューの操作列を字幕付きで再生し、実時間の遅延を表さない。Web 比較は同じ合成入力で、VMC の調整では Web が右矢印 10 回、ネイティブが Shift と右矢印 1 回。

~~~powershell
$env:UNVET_REPLAY_DIR=$out
$env:UNVET_EDIT_SHOTS="$out/actions"
New-Item -ItemType Directory -Force $env:UNVET_EDIT_SHOTS | Out-Null
~~~

動画生成後に以下を実行。実ウィンドウ試験は自分で作成した非表示デスクトップの対象ウィンドウに限定。通常の Web 版やネイティブ版が起動していない状態で行う。

~~~powershell
python apps/native/edit_video.py "$ff"
cargo build --manifest-path apps/native/Cargo.toml --offline --bin unvet-native --example pose_relay
python apps/native/window_probe.py target/debug/unvet-native.exe --edit
~~~

Windows でネイティブ8試験、隔離起動4回。ドラッグ100→130%、右矢印で131%、保存後のTOMLを確認。連番は動画作成後に代表画像のみ残す。
