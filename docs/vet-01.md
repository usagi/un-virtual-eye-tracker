# VET-01 — UNVET / UNUIT

- 対象は手元の unvet-2.2.0-rc.1.zip。SHA-256 AFD7747DEFB8767D5B602224BC19D45907ACFE2B294C16E5AE709CE13CFED249。既存 ZIP は変更していない。
- 同梱 LICENSE、README.md、THIRD_PARTY_NOTICES.md に UNUIT の表示を確認できず。EXE とデスクトップ DLL は手元の target/review/release の同名ファイルと一致。EXE に overlay.prepare と UNVET calibration がある。製品側ソースでは同オーバーレイが unuit-d2d に依存し Web が UNUIT CSS を取り込む。RC の About を起動しての確認や当時のソースとの再現ビルドは未実施。圧縮された表示資源の有無を EXE の文字列だけでは判定しない。
- GitHub Releases の一覧では 2.1.0 が Latest、2.2.0-rc.1 は確認できず。他経路での配布有無は未確定。
- 開発版では製品 LICENSE を保ち、THIRD_PARTY_NOTICES.md に UNUIT の原表示と MIT 全文を収録。Web 設定の About で展開可能。ネイティブ試作は --licenses で出力。原本と両同梱元の LICENSE の SHA-256 は E4F63B890EB0D722BBE70E6DB941EC0E125D4B837CDA8F0A5160D3918F8AAF9F。
- xtask でステージング時に表示を照合し、通常 ZIP と UNPM のどちらも生成後に再読込する。検査で失敗した出力は配布しない。次回候補作成時に実 ZIP で再検査し、新しいハッシュで配布判断を行う。新規の私有素材は追加していない。

## 2.2.0-beta.1

自作テーマは MIT。製品アイコンは [公式ブランドの扱い](../README.md) に従う。第三者の表示を維持し、[CI 手順](native-managed-release.md)に従って同梱物を照合する。
