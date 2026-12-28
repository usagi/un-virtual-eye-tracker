# unpm-build

UNシリーズの次版計算とポータブルZIP生成用のRustライブラリ。ネットワーク接続、公開、Git操作、製品ビルドを行わない。現行の配布形式はschema 2、Windows x64、直下ファイルだけ。実際にUNPMが配布元とファイルを照合できる製品はUNVETのみ。

## 製品への導入

公開前は製品からの相対パスを調整する。通常アプリに組み込まない場合は、製品のCargo.tomlに次を置き、examples/release.rs を製品側へコピーする。

```toml
[dev-dependencies]
unpm-build = { path = "../un-packagemanager/unpm-build", version = "=1.0.0" }
```

`cargo run --locked --example release -- STAGE OUTPUT MANAGER_EXE MANAGER_SHA256 MANAGER_VERSION 2.1.0` でUNVETの minor / alpha を計算し、既存の空でないステージからZIPを作成する。MANAGER_VERSION は固定した実行ファイルの版。2.1.0 以降の引数は製品の版履歴で、実運用では全履歴を渡す。例は Windows x64 のネイティブ版用。対象、ファイル一覧、変更区分、段階は製品に合わせて変更する。出力先ディレクトリは事前に用意する。別crateのxtaskから呼ぶ場合は **xtaskの [dependencies]** に同じ指定を置く。crates.io公開後は path を外せる。版計算だけなら default-features = false。

```rust
use unpm_build::{versioning::next,Version};
let history = ["2.1.0", "2.2.0-alpha.9"].map(|s| s.parse::<Version>().unwrap());
assert_eq!(next(&history, "minor", "alpha").unwrap().to_string(), "2.2.0-alpha.10");
```

## リリースの境界

1. 製品担当が対象コミット、直近の安定版を含む既存・予約済みの版、変更区分、段階を確定する。時刻・Gitコミット数・履歴の順序は採番に使わない。
2. 計算した版を製品本体・設定・配布名で一致させ、ビルドとライセンス集計を完了する。製品バイナリ内部の表示や互換性は呼び出し側で確認する。
3. 同梱するUNPMの版と信頼済みSHA-256を別途固定し、通常製品ファイルだけをステージする。Package::build は列挙外ファイル、パスを含む名前、重複、予定外のUNPM、既存出力を拒否し、ZIPを再読込して内容を照合する。Zipのファイル順は渡した一覧順。版が同じでもコンパイラーや依存関係の違うビルドのバイト一致までは保証しない。
4. 戻り値の tag、prerelease、sha256 を下書き前の検査に使う。配布物には Package::build を使用する。rehearsal はテスト専用。
