# U.N. Virtual Eye Tracker 2.2.0

**ミラーを見るときは首を振り、メーターを読むときは目だけを動かす。** ETS2・ATS 向けの「ドライビング」を追加しました。Web カメラと [U.N. Motion](https://github.com/usagi/un-motion) を組み合わせて利用できます。首の動きだけでも始められます。

**はじめて使う方は、`unvet-2.2.0-windows-x86_64.zip` を展開し、`unvet.exe` を起動してください。** U.N. Motion などでトラッキングを開始すると、運転席で首や目の動きを確認できます。

**2.1.0 をお使いの方は、[UNPM で今のフォルダーを選んで更新](../../migration-2.2.md)できます。** 旧版は自動で退避され、入力先や感度はそのまま引き継がれます。

## 右ミラーを見ながら、目は画面へ

右を向いてミラーが画面に入ったら、目を画面の中央に戻してみてください。首と目が反対に動いても、視点を右に保てます。首を正面に戻すと保持が解除されます。

![首が右へ22度、目が左へ24度のときも視点を右に56%保持する運転席](hold.png)

左のモニターで、黄色の「首」、青の「目」、緑の「視点」を見比べられます。ゲーム送信を止めたまま調整できます。

## 最初は「基本」の3項目から

運転席の右上で「ドライビング」を選びます。今までの首と目の配分を使うときは「通常の合成」に戻せます。

![基本タブと、左下の正面合わせ、右上の送信を許可](cockpit.png)

| こうしたいとき | 調整する項目 |
|---|---|
| 少し首を動かすだけで振り向きたい | 「首だけの開始角」を小さく |
| 反対側のミラーまで見渡したい | 「左右の感度」を高く |
| ミラーを見ているときに視点が戻ってしまう | 「視点の保持」を高く |

## 上を見るときと下を見るときを別々に調整

たとえば下の計器を見ただけでカメラが動く場合は、「上下」で「下向きの不感帯」だけを広げてみてください。画面例では上向きが6°、下向きが14°です。「左右」でも方向別に調整できます。

![上下の不感帯と感度を個別に設定する例](pitch.png)

数値を押して直接入力するか、矢印キーで微調整し、「すべて保存」を押します。

## ゲーム画面のまま正面を合わせる

停車して「自動で正面合わせ」の下に表示されたキーを押し、いつもの姿勢で十字の中央を見てください。計測に成功するとそのまま適用されます。「前の正面に戻す」で取り消せます。

キーを変えるには表示横の鉛筆を押します。ゲームが修飾キーを無視して反応する場合があるので、候補を選んだ後も停車中に確認してください。画面例のキーは設定によって異なります。

## 表示言語を切り替える

「アプリ設定」→「一般」→「表示言語」で、自動・日本語・English を選べます。入力途中の値や正面合わせの結果を維持したまま、診断や正面合わせの案内も切り替わります。

**English & Japanese UI.** Choose **App settings → General → Language**. [English setup and tuning guide](../../../README.en.md) · [English cockpit screenshot](cockpit-en.png)

## いつもの操作はどこへ？

- 日常の調整は「運転席」、入力先や出力方法の設定は「アプリ設定」にまとまっています。
- 起動時はゲームへの送信が停止しています。入力を確認して「送信を許可」を押してください。VMC 転送は独立しています。
- 次回の更新は「アプリ情報・更新」から同梱の UNPM を開けます。ゲームが DLL を使用しているときは、ゲームを終了してから再確認してください。
- 更新中に PC や UNPM が停止しても、同じ Windows ユーザーで単独版 UNPM を開くと自動復旧を試みます。

[更新手順と、更新が止まったときの対処](../../migration-2.2.md)

*画像は 2.2.0 の画面です。視点保持の例は試験用の入力を再生したもので、ゲームへの送信は停止しています。*

## β.1 をお使いの方へ

操作画面の共通部品と、同梱する UNPM を更新しました。旧 UNMF/Z から移る場合は U.N. Motion も更新し、同じ PC で動きの名前をそろえてください。

## Check the mirror without losing sight of the screen

With Driving Mode, turn your head toward the mirror, then look back at the screen with your eyes. Face forward to release the hold. Start your tracker and UNVET before ETS2 or ATS. Center while parked, then enable game output. Output starts off every time.

![Right mirror hold with game output off](hold-en.png)

Coming from 2.1.0? Back up your folder and select it in standalone UNPM to migrate. Since beta.1, the UI framework and bundled manager have been updated. Update both ends of legacy UNMF/Z connections. To roll back, quit the game and restore the previous version with its matching settings.
