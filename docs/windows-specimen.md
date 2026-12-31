# 標本室を Windows で動かす

同じ [Rust の標本室](../src/bin/asase/specimen.rs) を Mac でビルドし、Windows x64 の実行ファイルを作る。Windows へ渡すのは `specimen.exe` だけ。素材・シェーダーとも内蔵している。Windows に Rust、Zig、Blender、開発用 SDK を追加する必要はない。

[起動方法と操作一覧](windows-specimen-release.md)

## ビルドと比較

[Mac での初回準備と Zig の配置](build.md)を済ませ、リポジトリのルートで実行する。

```sh
./project doctor windows specimen
./project build windows specimen
```

出力は `target/x86_64-pc-windows-gnu/release/specimen.exe`。以前の `tools/gpu/build-windows.sh` も同じ入口を呼ぶ。操作説明を同梱した ZIP は `./project package windows specimen` で作れる。

[比較スクリプト](../tools/gpu/compare-windows.sh) は Mac の ffmpeg と、段階1で用意した SSH 設定を使う。両方をビルドし、[専用の保存先](experiment-storage.md#段階5-windows-の実験領域)に毎回別の作業ディレクトリを作る。exe と [遊泳シーン](../scenes/specimen/swim.scene) だけを転送し、計測結果と PNG を Mac の `target/windows-link/specimen-dx12-*/` に回収する。Windows 側にも exe と計測結果が残る。

```sh
tools/gpu/compare-windows.sh
```

## 共通化した範囲

- モデル、動き、カメラ、入力の解釈、観察シーンと計測ログを Rust で共有。既存の転送サイズとオフセットの検査を Windows でもビルド時に通す。
- 移植後の整理で、[生物の姿勢・材質](../src/bin/asase/shader.rs)と[台座の変換・照明](../assets/shaders/specimen.h)は Metal と HLSL の両方で直接コンパイルするように変更した。Windows では [頂点とテクスチャの定義](../native/windows/bindings.hlsl)と[各ステージの入口](../native/windows/specimen.hlsl)を用い、起動時にコンパイルする。
- [Direct3D 12 側](../native/windows/renderer.h) はハードウェアの中から専用メモリが最大の対応 GPU を選択し、実際の機種をログに残す。この PC では最初に列挙された GPU は内蔵 Radeon だった。影は 2048²、半透明のヒレは深度テストのみ、色は BGRA8、4× MSAA。外皮は WIC で読み込み、起動時に縮小画像を作る。フレームごとにフェンスを待ち、定数バッファの書き換えと描画を直列化する。
- SSH のセッションでは DXGI の画面出力の作成時に 0x887A0022 が返った。比較スクリプトは非表示の Win32 ウィンドウにキー入力とサイズ変更を送り、オフスクリーンで動作を検査する。デスクトップでの表示、垂直同期、マウスの操作感は別途確認する。

## 最初の測定

1600 × 1000、同じ遊泳を 60 Hz 刻みで再生。30 フレームの予熱後に 180 フレームを計測。GPU 時間は影から MSAA の解決まで。画面表示・ファイル保存・転送を含まない。

| GPU | 初回の中央値 / p95 | 再計測の中央値 / p95 |
| --- | --- | --- |
| Apple M2・Metal | 1.529 / 2.604 ms | 2.354 / 4.537 ms |
| RTX 4070 Ti SUPER・Direct3D 12 | 0.211 / 0.212 ms | 0.211 / 0.216 ms |

カメラと照明の記録は全 210 フレームで一致した。姿勢のハッシュは 10,710 件中 1,605 件で異なり、記録した位置と向きの各成分の最大差は 0.00000759。静止画 5 枚の RGB の平均絶対差は各画像で 0.115〜0.122 / 255。背景を含む全画面の値なので、細いヒレ、眼や口の輪郭などは拡大して見ること。M2 の計測にはばらつきがあり、標本室の所要時間の比を「浅瀬」全体や実際の表示 fps にそのまま当てはめることはできない。
