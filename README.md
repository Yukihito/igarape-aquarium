# Igarapé

南米の淡水水槽をイメージした、macOS 用のリアルタイム 3D アクアリウムです。カージナルテトラ26匹、ラミーノーズテトラ18匹、エンゼルフィッシュ3匹が、流木と水草の間を泳ぎます。砂地には4匹のヤマトヌマエビがいて、歩いては立ち止まり、前脚で底をつまみます。

## 起動と操作

同梱の `Igarapé.app` は Apple Silicon 用です。Finder でダブルクリックすると水槽が開きます。「表示」メニューから操作案内を開けます。

| 操作 | 効果 |
| --- | --- |
| ドラッグ | 水槽を左右・上下から観察 |
| スクロール・ピンチ | ズーム |
| スペース | 遊泳を一時停止・再開。一時停止中も視点を操作できます |
| E | 手前のヤマトヌマエビを追う接写に切り替え |
| R | 初期視点に戻る |
| Control + Command + F | フルスクリーン切り替え |
| Command + Q | 終了 |

## ビルド

Metal 対応の Mac、Rust（edition 2024 対応）、Xcode のコマンドライン開発ツールが必要です。このディレクトリで以下を実行します。

```sh
./build-app.sh
open target/release/Igarapé.app
```

Cargo の依存パッケージは0件です。ビルドスクリプトはローカルの Apple Clang と libtool を呼び出し、AppKit、Foundation、Metal、MetalKit、QuartzCore にリンクします。シェーダーをバイナリに埋め込み、起動時に Metal でコンパイルします。メッシュ、模様、水景はすべて手続き的に生成しています。

## 実装

- `src/fish.rs` で魚種ごとの魚体、ひれ、遊泳軌道、群れの間隔を定義しています。
- `src/shrimp.rs` でヤマトヌマエビの体節、脚と触角の形状、砂地に沿う歩行と採餌のリズムを定義しています。
- `src/habitat.rs` で砂床、石、分岐する流木、複数の形の水草を生成します。
- `src/main.rs` でシミュレーションの時刻とカメラを管理します。
- `assets/water.metal` で尾や水草を変形し、影、水中での光の減衰、水底に揺れる光紋を描画します。
- `native/window.m` は AppKit ウィンドウ、入力、Metal への描画命令、PNG 出力を担当する Objective-C の接続部分です。

## 確認

```sh
cargo test --locked --offline
cargo tree --locked --offline
cargo run --release --locked --offline -- --snapshot aquarium.png --time 12
```

最後のコマンドは、指定した秒数の水槽を同じ描画処理で 1600 × 1000 の PNG に保存します。
