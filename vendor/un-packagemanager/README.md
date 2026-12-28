# un-packagemanager

UNシリーズの製品本体から、現在の配置に同梱した UNPM を開くための小さなRustライブラリ。GUI本体は別配布。製品側の通常依存に入れる。配布用の unpm-build は xtask または開発依存に限定する。

```toml
[dependencies]
un-packagemanager = { path = "../un-packagemanager/un-packagemanager", version = "=1.0.0" }
```

```rust
fn package_manager(launch: bool) -> std::io::Result<bool> {
    un_packagemanager::bundled("unvet", launch)
}
```

- false を渡すと、実行中の製品と同じフォルダーにあるマネージャーとスキーマ2の管理情報を調べる。片方でも無い場合は Ok(false)。管理情報が不正な場合は Err。
- true を渡すと、管理情報の製品IDとマネージャーのSHA-256を確認してから直接起動する。Ok(true) は子プロセス起動成功まで。ローカルの照合は破損検出用で、管理情報自体の真正性を証明しない。
- 呼び出し元は通常どおり動作を継続し、終了要求を受けたら設定保存やデバイス解放を済ませて終了する。配置登録、更新候補の確認、更新の同意、親プロセスの照合、再起動は対応するUNPM本体の責務。アプリ起動だけで自動登録やネットワーク通信は発生しない。
- 実証対象は Windows x64 の UNVET。相対パスはこのリポジトリと利用側の Cargo.toml の位置に合わせる。
