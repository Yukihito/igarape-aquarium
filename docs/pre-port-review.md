# Windows 移植前のコードレビュー

基準は [4e2a1b9](https://github.com/Yukihito/igarape-aquarium/tree/4e2a1b9fe41fcf5c4d93d29d1089c55af986f8e0)。[2台のGPUを使う計画](gpu-roadmap.md) の段階 0 に対応する。対象は Igarapé、浅瀬、標本室とビルド・観察・テスト。Rust、Objective-C、ヘッダ、Metal、シェルの計106ファイル、41,473行を棚卸しした。データの流れと障害の影響が大きい箇所を重点的に読み、再現試験を組み合わせた。個々の造形式や全操作の総当たりは対象外。

**今の実装を残し、同じ場面を繰り返し測れる状態から整理を始める。** 最大の懸念は、CPU が出した姿勢と画面上の形の間にある変換を、別の描画環境でどう確かめるか。まずアノマロカリス1匹の頭、ヒレ、尾、付属肢先端について、直進・旋回・捕食の同じ瞬間を比べたい。Mac で完結する制作環境と外部 Rust クレート 0 件を維持する。

## 優先順位

P1 は移植に先立つ整理で優先するもの。P2 は関係する処理を変更するときに扱うもの。P3 は軽い保守。番号は登録順で、全件の終了を Windows PC との連携開始条件にはしない。

| 優先 | Issue | 根拠と最初の作業 |
|---|---|---|
| P1 | [#101 操作・挙動・負荷の再現](https://github.com/Yukihito/igarape-aquarium/issues/101) | 水槽の観察ツールは残っているが、浅瀬の以前の比較用ドライバは Git 管理外。歩行から発見、刺激、逃避、追跡までを固定刻みで記録する。 |
| P1 | [#102 水槽の給餌テスト](https://github.com/Yukihito/igarape-aquarium/issues/102) | 同じ Mac で debug と release で餌を取る個体が変わった。最初の分岐を追い、どの精度で再現を保証するか決める。 |
| P1 | [#103 描画先の復旧](https://github.com/Yukihito/igarape-aquarium/issues/103) | 一時的な確保失敗から戻れない経路を再現。描画先とキャッシュが完成した時点を明確にする。 |
| P1 | [#104 Rust 共通部分のビルド](https://github.com/Yukihito/igarape-aquarium/issues/104) | Apple 固有の処理を分離し、生物・メッシュのテストを独立させる。 |
| P1 | [#105 ネイティブ境界](https://github.com/Yukihito/igarape-aquarium/issues/105) | 配列の容量・単位・借用期限を明示し、失敗時に書き込まないことも検査する。 |
| P1 | [#106 姿勢から表示形状まで](https://github.com/Yukihito/igarape-aquarium/issues/106) | 姿勢の値の意味と転送用への格納を分離する。標本室の変形後の基準点を取得し、書き出しの比較に使う。 |
| P2 | [#107 材質と描画区間](https://github.com/Yukihito/igarape-aquarium/issues/107) | 全景メッシュで区間、頂点、材質に応じた参照先を自動検査する。 |
| P2 | [#108 Metal の依存整理](https://github.com/Yukihito/igarape-aquarium/issues/108) | 標本室の起動時に道路や空のシェーダーまでコンパイルしている。生物の共通関数を分け、描画パスの対応を明示する。 |
| P2 | [#109 水際の判定](https://github.com/Yukihito/igarape-aquarium/issues/109) | 水面への刺激を受け付ける判定と、波を遮る場所の不一致を確認した。 |
| P2 | [#110 入力と時刻](https://github.com/Yukihito/igarape-aquarium/issues/110) | タップ地点の計算が状態更新を再実行する。表示中の視点を副作用なしで読めるようにする。 |
| P2 | [#111 標本室の背景とUI](https://github.com/Yukihito/igarape-aquarium/issues/111) | コード上、起動時の白背景指定が AppKit 側のラベル色に反映されない。ウィンドウでの確認から始める。 |
| P3 | [#112 記述と素材](https://github.com/Yukihito/igarape-aquarium/issues/112) | レビュー時の README はエビの触角を含めていなかった。現在は[転送サイズ表](../README.md#rustとmetalのデータ受け渡し)を実装と照合し、[アプリ別のビルド条件](../README.md#ビルド)に使用中・保管中の素材を記載した。 |

## 判断の根拠

### 生物・地形・時間

- **残したい設計**　[水槽の固定刻み](../src/aquarium.rs)はエンゼル、テトラ、エビの行動の順を明記し、同じ群れの開始位置を共有している。[浅瀬の遭遇処理](../src/life/passage.rs)は描画から独立した接触時計を持ち、三葉虫の足跡を復元できる。両者の時間の進め方を無理に統一する必要はない。
- **水槽の実測**　同じ sand.scene の餌10番を、debug では34.5秒にラミーノーズ7番が、release では38秒にカージナル2番が食べた。CSV の最初の差は給餌前の2.625秒、カージナル25番の向きが −1.6425136 と −1.6425139 だった。これは記録に現れた差で、原因の演算は未特定。大きな [魚群行動モジュール](../src/fish/behaviour.rs) を分割する前に、移動・回避・餌の候補選択のどこで判断が分かれるか記録する。撮影の基準と、個体が入れ替わっても守るべき接触・餌の保存・完食のテストを分ける。
- **浅瀬の実測**　外部刺激なしで遭遇時計を0秒から1秒ずつ進めた場合と、直接開始した場合を60、180、181、200、240、300、600秒で比較。8匹の位置と足跡配列は全て一致。180秒の履歴上限を理由に作り直す必要は見つからなかった。歩行を同じ向きで8秒間、30・60・120 Hz で進めると水中の着地は全て11回。最終視点の高さには最大約1.6 mmの差があった。入力列比較では刻み幅も固定する。
- **地形の実測**　[舗装の高さ](../src/street.rs) はメッシュと同じ対角線で補間する。一方、タップに使う flooded と、[水際マップ](../src/street/shoreline.rs) で露出した固体を含める範囲が違う。全景の1 cm格子で x が −4.345〜4.995 m、z が −10.895〜10.895 m のセル中心を走査。水ありかつマップが [0,0] の地点は1,599個、周囲5×5セルも同じ地点は672個。例は (4.425, −6.115) m。画面上の誤反応の頻度は未計測。地面・接地・水面露出は異なる用途なので、同じ高さ関数に全部を押し込まない。

### 造形・描画・データ転送

- [共通の生物造形](../src/life.rs) と [標本室の姿勢](../assets/specimen.metal) は既に多くを共有している。ところが、ヒレは Metal で動き、標本室ではさらに移動と向きを打ち消す。三葉虫の脚は別配列の変位も受ける。将来の書き出しでは、どの座標系でどこまで変形済みかを記録する。CPU と別 GPU の全画素一致を最初の合格条件にすると材質差と形状差を切り分けられない。
- [レイアウト検査](../build.rs) は Rust、Clang、Metal 間でサイズとオフセットを照合し、[負例](../tests/layout.rs) もある。維持したい。浅瀬の姿勢は51枠 × 80 = 4,080バイト、脚先は8 × 32 × 16 = 4,096バイトで、現行の定数転送の検査上限まで残り16バイトと0バイト。現状は範囲内。個体数を増やす際に固定長配列の拡大だけでは済まない。型の一致は、ポインタの寿命や各成分の意味までは保証しない。
- 実際の構築順で全景を生成すると頂点2,077,820、インデックス9,757,053、最大参照2,077,819。両配列の要素分で約164 MiB。非有限値や長さ0.01未満の法線は簡易検査で0件。これは GPU 全体の使用量ではない。形状を常に二重保持する設計は避け、先に区間と参照先を検証する。
- [描画先](../native/asase.m) で _sceneZ の初回だけ nil を返すようにした作業用コピーでは、1600×900の sizeFor: が3回連続失敗し、再確保は初回だけ。_world の寸法だけで再構築を判断している。空や足跡の更新後に後続処理が失敗すると、未送信の描画内容をキャッシュ済みと扱う可能性もある。こちらは静的レビューでの指摘。通常時のメモリ不足やリークを確認したわけではない。
- [標本室](../src/bin/asase/specimen.rs) は空と浅瀬本体のシェーダーも連結する。描画パスの番号とテクスチャの割当、材質の識別値を追えるようにする。大規模な描画エンジンの抽象化は、二つ目の実装で共通する責務が分かってから判断する。

### ビルド・テスト・運用

M2、macOS、rustc 1.94.1。アプリの製品コードは変更していない。故障注入、時刻比較、メッシュ計測は target/review/probe の一時コピーだけで実施した。

| 確認 | 結果 |
|---|---|
| cargo fmt --all --check | 成功 |
| cargo clippy --locked --offline --all-targets | 成功。重複を除き7箇所に書式・条件式などの提案。独立した作業にはせず関連箇所を直す際に扱う。 |
| debug のテスト | 浅瀬140、標本室117、レイアウト1が成功。水槽は143件中142件成功。失敗は単体再実行でも再現。最初の失敗で未実行の対象は別途実行した。 |
| release のテスト | 全401件成功。浅瀬と標本室で同名の life / street テスト108件を含む。 |
| Metal の起動時コンパイルと撮影 | 3アプリ全て成功。浅瀬の初期・捕食時刻・足跡、標本室の頭部、水槽の5枚。ウィンドウ操作や長時間負荷の保証は含まない。 |
| 別OSへの型検査 | 現状は build.rs の macOS 限定検査で停止。コピーでレイアウト生成を残し、Apple のネイティブビルドと GameController のリンク指定だけを macOS に限定したところ、aarch64-unknown-linux-gnu 向けの浅瀬・標本室の cargo check が成功。リンク・実行・Windows 対応は未検証。 |

リポジトリには Rust の外部依存がない。LFS 管理の PNG は12点で、浅瀬の埋め込みは11点、標本室はそのうち外皮1点を使う。旧柵の asase_rail.png は現行のソースに参照がない。削除の必要性は低い。Mac 固有のウィンドウや入力を持ち込まずにテストする方が、依存を増やすより先に効く。

## 画像を取得する前からビルド条件を確認する

#112 の確認手順。既存の作業ツリーはそのままに、Git LFS を導入済みの Mac で新しいクローンを用意する。リポジトリのルートから実行し、ローカルの Git と LFS に保存済みのデータを使う。

```sh
work=$(mktemp -d)
GIT_LFS_SKIP_SMUDGE=1 git clone --depth=1 "file://$PWD" "$work/igarape"
cd "$work/igarape"
git lfs install --local
git lfs ls-files
cargo test --locked --offline --lib transfer_sizes_match_readme -- --nocapture
cargo build --locked --offline --bin igarape
```

この時点で `cargo check --locked --offline --bin specimen` と `cargo check --locked --offline --bin asase` は未取得の PNG 名と取得方法を表示して失敗する。次に外皮だけを取得して標本室を作り、続いて旧柵を除く画像を取得して浅瀬を作る。

```sh
git lfs pull --include="assets/asase_cuticle.png"
cargo build --locked --offline --bin specimen
git lfs pull --exclude="assets/asase_rail.png"
cargo build --locked --offline --bin asase
git lfs ls-files
```

最後の一覧で旧柵だけが `-` のままでも3アプリを起動できる。必要なら `git lfs pull` で旧柵も取得できる。

## 再確認用のコマンド

以下は Metal を使える Mac で3アプリをまとめて検査する手順。浅瀬に必要な PNG を取得し、リポジトリのルートで実行する。出力先には新しいディレクトリを使う。テストは失敗後も残りの対象を確認する。#104 以降は [共有 Rust の検査](../README.md#共有-rust-コードの検査) を別 OS でも画像なしで実行できる。

```sh
cargo test --locked --offline --all-targets --no-fail-fast
cargo test --release --locked --offline --all-targets --no-fail-fast
cargo build --locked --offline --bins
cargo build --release --locked --offline --bins
out=$(mktemp -d target/recheck.XXXXXX)
for mode in debug release; do
    target/$mode/igarape --replay scenes/sand.scene --time 38 --trace "$out/sand-$mode.csv"
done
diff -u "$out/sand-debug.csv" "$out/sand-release.csv" | head -30
target/release/asase --snapshot "$out/initial.png"
target/release/asase --view 1 --time 26.2 --snapshot "$out/hunt.png"
target/release/asase --view 13 --time 18 --snapshot "$out/tracks.png"
target/release/specimen --view 2 --snapshot "$out/specimen.png"
target/release/igarape --time 12 --snapshot "$out/tank.png"
```

上記の静止画と[過去の性能計測](asase-effects.md)は出発点になる。歩行・刺激・逃避の入力列、静止時と移動時の継続計測、クリーンな環境からの再現は #101 に残す。作業用コピーや撮影結果は Git に含めていない。

## 前回からの未解決事項

- [#32 接地面](https://github.com/Yukihito/igarape-aquarium/issues/32) と [#33 材質](https://github.com/Yukihito/igarape-aquarium/issues/33) は水槽側の課題。#109 と #107 の経験を後で持ち帰れる。先に共通化する必要はない。
- [#36 スモークテスト](https://github.com/Yukihito/igarape-aquarium/issues/36) は現行の native/window.m に15秒で失敗終了する処理が既にある。継続失敗を実際に注入して、終了理由と終了コードを確認してから判定する。#103 は浅瀬の通常描画の復帰で別件。
- [#37 微小な画素差](https://github.com/Yukihito/igarape-aquarium/issues/37) は引き続き保留。今回の #102 は描画前の行動ログで個体が変わる問題なので別に扱う。
