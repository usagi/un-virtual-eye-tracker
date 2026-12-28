# U.N. Virtual Eye Tracker · UNVET

**首を少し右へ。目を画面に戻しても、ミラーは視界の中に。**<br>
Turn your head to check a mirror. Keep looking at the screen.

[![Windows CI](https://github.com/usagi/un-virtual-eye-tracker/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/usagi/un-virtual-eye-tracker/actions/workflows/ci.yml)
[English guide](README.en.md) · English & Japanese UI · [公開版をダウンロード](https://github.com/usagi/un-virtual-eye-tracker/releases/latest) · [取扱説明書](docs/manual.ja.md) · [2.2.0 の変更点](docs/releases/2.2.0/README.md)

![UNVET 2.2.0 の運転席で、首を右に22度、目を左に24度動かしても、視点を右に56%保持している様子](docs/releases/2.2.0/hold.png)

*2.2.0 の入力再生例。黄は首、青は目、緑はゲームに送る視点です。送信は停止中です。*

UNVET is a Windows app written in Rust that turns face tracking into camera control for Euro Truck Simulator 2 and American Truck Simulator.<br>
Use a webcam with [U.N. Motion](https://github.com/usagi/un-motion), or connect iFacialMocap, VMC/OSC or UNLink. No dedicated eye tracker is required.<br>
In this 2.2.0 replay, the head turns right (+22°), the eyes look left (−24°), and the view stays 56% to the right.

UNVET は、フェイストラッキングで ETS2 / ATS の視点を操作する Windows アプリです。Webカメラなら [U.N. Motion](https://github.com/usagi/un-motion) と組み合わせて使えます。すでに配信で使っている iFacialMocap、VMC/OSC、UNLink の入力も利用できます。

表示言語は「アプリ設定」→「一般」→「表示言語」で、自動・日本語・English から選べます。

**2.1.0 をお使いの方へ**　[UNPM で今のフォルダーを選んで更新](docs/migration-2.2.md)すると、設定をそのまま引き継げます。ZIP の上書きは不要です。

## ドライビングモード（2.2 から）

計器やナビを目だけで見たときに、視点が動きにくくなります。ミラーを見るときは首を振り、画面を見やすいところまで少し首を戻しても、視点をその方向に保てます。正面まで戻ると保持を解除します。

### 使い始める

1. [Windows x64 用の ZIP](https://github.com/usagi/un-virtual-eye-tracker/releases/latest) を展開し、ゲームより先に **`unvet.exe`** を起動します。
2. 同じ PC の U.N. Motion で入力を開始し、UNVET の「アプリ設定」→「接続」で「UNLink」を選びます。両方で動きの名前をそろえ、運転席で「ドライビング」を選びます。首を動かして、左の「首」と「視点」が動くか確認します。
3. ゲームを起動し、停車中に「自動で正面合わせ」の下に表示されたキーを押します。十字を見て適用を確認したら「送信を許可」を押します。

感度や視点の保持を調整したら「すべて保存」を押してください。ゲームへの送信は起動ごとに停止した状態から始まります。[画面で見る調整例](docs/releases/2.2.0/README.md)

UNLink では首の入力だけでも運転できます。「目の入力だけが届いています」と表示されたときは、U.N. Motion で首の姿勢が出力されているか確認してください。入力は届いていても追跡できない場合は、顔の検出と後処理の設定を確認してください。送信フィルターが有効なときは対象ゲームを前面に戻して確認します。

<details>
<summary>2.1.0 以前の操作方法</summary>

以下は旧版同士の手順です。現行の UNLink には接続できません。

ドライビングモードは 2.2.0 から利用できます。2.1.0 では次の手順で視点を操作します。

## 一般的な使い方

1. `unvet-desktop.exe` を起動する。
2. `Input Source` で "VMC / OSC UDP" など入力したい元を選択する。
    - 旧版の UNMF/Z 出力を使う場合は "UNMF/Z" を選択
      - 同じPCのU.N. Motionは接続方法を`Auto（同じPC）`のまま使用
      - LAN内の別PCでは`Address（LAN）`を選び、U.N. Motionに表示された`IP:port`を入力
      - 既定のbase keyは `un-motion/frame`
      - 既定のtopic modeは `frame` で、subscribe keyは `un-motion/frame/v1`
    - iFacialMocapを使う場合は基本的には "iFacialMocap UDP" を選択
    - WaidayoあるいはVMC対応アプリを使う場合は "VMC / OSC UDP" を選択
      - 受信するポート番号を変更したい場合は VMC/OSC UDP Port で指定
3. `Output Backend` で "ETS2 / ATS" など出力したい先を選択する
4. フェイストラッキングアプリのリセットやキャリブレーション等があれば行う
5. 正面（中心）を向いた状態でUNVETの `Recalibrate Neutral Pose` ボタンを押下
6. ETS2/ATSなどの対応ゲームを起動してゲーム内でヘッドトラッキングを有効にするなどして楽しむ
    - ETS2/ATSの場合はゲーム内のキーバインドでヘッドトラッキングON/OFFを切り替えできるようにすると便利です
    - 画面に対していまひとつ視線入力があっていないと感じた場合は、 `Axis Tuning` で調整してみてください。入力ソースによってYaw, Pitchが反転したり、お使いの画面解像度などによってYaw, Pitchに適度な倍率をかけるといい感じになるかもしれません。
    - 入力ソース側の安定性に応じて `Output Easing` を調整するのもよいかもしれません。

※UNVETには出力クラッチ機能があります。現在の割り当ては設定画面で確認できます。新規設定では Ctrl+Shift+F12 で出力するかどうかをトグルできます。Absolute Pointer出力などで解除したくなった際に使うとよいかもしれません。

</details>

## VMC/OSC パススルー (Waidayo -> UNVET -> Warudo)

UNVETはVMC/OSC入力を受け取りながら、同時に生のUDPパケットを別アプリへパススルーできます。

- 例: Waidayo -> UNVET -> Warudo
- 用途: UNVETでETS2/ATSやマウス/キーボード出力を行いつつ、同じ入力をWarudoなどでも同時利用

設定方法:

1. Input Sourceで `VMC / OSC UDP` を選択
2. `VMC OSC Passthrough` を有効化
3. 転送先を `host:port` 形式で追加（例: `127.0.0.1:39541`）

設定ファイルでの例:

```toml
[vmc_osc_passthrough]
enabled = true
targets = ["127.0.0.1:39541"]
mode = "raw_udp_forward"
```

注意:

- パススルー先にUNVET自身の受信ポートを指定すると自己ループになるため、自動的に除外されます。
- 元入力のキャプチャFPSが低い場合、パススルー先も同じく低FPSになります。

## おすすめの入力ソース

### Waidayo; Face ID に対応した世代の iPhone/iPad を使える場合

FaceID に対応した世代の iPhone/iPad を使える場合はおそらく最高の選択肢です。実際に試した中で最も安定していて高精度に思い通りの動作を実現できました。iFacialMocapも悪くないですが、Waidayoの方がかなり安定したフェイストラッキングの入力ソースとして使え、必要に応じてUNVET以外にも複数のアプリで同時受信できる点も嬉しい場合が多いです。

### そこそこ性能の良い Webcam + VMC対応アプリ; (WebcamMotionCapture/VSeeFace/etc.)

そこそこ性能の良い Webcam とは、グローバルシャッター方式で640x480以上の解像度で60fps以上のフレームレートを出せて、かつお使いの環境に合わせてしっかり顔を捉えてフェイストラッキングに適した設置がされた状態のカメラを指します。

もちろん、ローリングシャッター方式で320x240程度の解像度で30fps程度のフレームレートのカメラでも大抵のWebcamフェイストラッキング対応アプリで動作は可能ですが、あまり精度よくトラッキングできないと思います。

恐らくアプリ選びよりもカメラ選びの方が重要なポイントになります。

アプリ側でも例えばWebcamMotionCaptureであれば「トラッキングスムーズ」などの設定を調整したり、各種フェイストラッキング関連の調整を行うことである程度はカメラ性能をカバーできます。また、NVIDIA Broadcastなどの映像フィルタリングアプリを組み合わせるなどして、できるだけ安定して顔を捉えられるようにするのも効果的な場合があります。

## `unvet` と `unvet-cli` の違い

- GUI (`unvet.exe`): GUIで操作できるコントロールパネルアプリ。入力ソースや出力バックエンドの切り替え、リアルタイムのトラッキング状態の表示などが可能。少し重い。
- CLI (`unvet-cli.exe`): クロイガメンで動いてログがでるマニアック版。GUI版で設定が完成済みであとはとにかく軽く動かしたい場合などに便利かもしれません。少し軽い。

どちらも同じ設定ファイルを読み込んで同じ動作をします。リッチなGUIが欲しいかどうかで使い分けて下さい。よくわからない民はとりあえずdesktop版を使いましょう。

## NPClient/TrackIR 互換レイヤーについて

ETS2/ATSのヘッドトラッキングは、もともとはNPClientというソフトウェアを介してTrackIRというハードウェアからの入力を受け取る形で実装されています。UNVETがETS2/ATSのヘッドトラッキング出力に対応するために、このNPClient/TrackIRのプロトコルレベルでの互換性を実装する必要がありました。

この互換レイヤーは、UNVETのコア処理とは独立したモジュールとして実装されており、UNVETのETS2/ATS出力バックエンドがこの互換レイヤーを介してゲームと通信する形になります。これにより、UNVETはNPClient/TrackIRと同等のインターフェースを提供しつつ、独自のコア処理や将来的な拡張も柔軟に行えるようになっています。また、互換レイヤーのインストールはUNVETの実行時に自動的に行われるため、ユーザーは特別な手順を踏むことなくETS2/ATSでのヘッドトラッキングを利用できます。

互換レイヤーのアンインストールには `unvet-uninstall-compatible-layers.exe` を利用できます。

- 実行場所: `unvet.exe` と同じフォルダー
- 権限: 通常は管理者権限不要（HKCU 配下のみ操作）
- 動作: このインストール先を指している互換レジストリーキーだけを削除し、同梱互換ファイル（`NPClient64.dll` / `NPClient.dll` / `TrackIR.exe`）を削除
- 事前確認: `unvet-uninstall-compatible-layers.exe --dry-run`

## Rust での実装

受信した首と目の動きから視点を計算する処理を、入力方式やゲームへの出力から分けています。たとえば UNLink で受け取った頭の向きを使い、ゲームへの送信を止めたまま運転席で視点の保持を調整できます。

[入力と視点計算](crates/core/) · [UNLink と UNMF 2](crates/input-unmf-z/) · [ETS2 / ATS 出力](crates/output-ets2/) · [UNUIT ネイティブ画面](apps/native/)

## Acknowledgements

This project was inspired by head-tracking tools such as opentrack:
<https://github.com/opentrack/opentrack> (ISC License)

UNVET is an independent implementation written in Rust.
This repository does not include opentrack source files.
Some interoperability behaviors and protocol-level constants are intentionally
implemented for compatibility with established head-tracking ecosystems.
For attribution and licensing details related to this compatibility work, see
THIRD_PARTY_NOTICES.md.

## License

[ソースコードは MIT](LICENSE) です。[第三者の権利表示](THIRD_PARTY_NOTICES.md)も参照してください。

## Author

[usagi / USAGI.NETWORK](https://usagi.network)

## ライセンスと公式ブランド

自作のコード、テーマ、操作を示すピクトグラムは MIT です。公式名称、公式・製品ロゴ、アプリアイコン（トレイ画像を含む）は別扱いです。公式版の利用・無改変での再配布（権利表示を保持）、ソースに含めたままの複製と手元でのビルド、紹介・レビュー・サポート・互換性説明での事実に即した掲載ができます。ロゴとアイコンは縦横比を保つ縮小を除き加工せず、公式提供や提携と誤認させないでください。改変版や独自ビルドの配布には独自の名称とアイコンを使い、公式ロゴを配布者の目印にせず、出典を残してください。ブランド素材単体の再配布・改変・転用には別途許諾が必要です。法令上の利用や既存の許諾を制限しません。独立作品と第三者素材にはそれぞれの条件が適用されます。
