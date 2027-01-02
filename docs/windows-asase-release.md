# 浅瀬  /  Windows 版

Windows 11 x64、Direct3D 12 対応 GPU 向け。ZIP を展開して `Asase.exe` を開く。画像、街路の照り返し、シェーダーは内蔵。開発環境や Blender のインストールは不要。初回の画面が出るまでにシェーダーの準備時間がある。

## 水たまりで一匹を見つける

道を歩き、大きめのくぼみの縁でしゃがむ。泥のように見える影を画面中央に合わせ、泳いでいる個体を追う。水面を叩いてみる。元の場所へ戻り、今度は砂底に残った小さな足跡を探す。

| 操作 | キーボード・マウス | Xbox |
| --- | --- | --- |
| 歩く・見回す | WASD または矢印・最初の左クリックで視点を捕捉 | 左・右スティック |
| しゃがむ・立つ | C | A |
| 水面を叩く | 歩行時は捕捉後に左クリック、鑑賞時は叩きたい位置をクリック | X |
| アノマロカリス・三葉虫を追う | 1・2 | 十字キー左・右 |
| 前後の個体に切り替える | 英語配列で [ と ] | LB・RB |
| 接写で周囲を見る・距離を変える | 左ドラッグ・ホイール | 右スティック・左右トリガー |
| 歩いていた場所に戻る | Esc または F | B または Y |
| 歩行と鑑賞を切り替える | F | Y |
| 通常画質と高画質を切り替える | Q | ビュー（四角が重なったボタン） |
| 時間を止める・再開する | Space | メニュー |
| 朝日・木漏れ日を見る | 5・6 | |
| 画面を閉じる | Alt + F4 またはウィンドウの × | |

歩行中に近くに対象がいないときはその場に留まる。F で鑑賞に切り替えてから 1・2 を押すと、直接追える。別のアプリから戻ったら、一度両スティックとトリガーを離す。

## 輪郭・反射・影を見比べる

起動時は通常画質。Space で時間を止めて Q を押すと、同じ瞬間を見比べられる。現在の画質はタイトルバーに表示する。ウィンドウの大きさを変えても設定は維持される。終了後には保存しない。

| 設定 | 主画面の MSAA | 反射画像の縦横 | 太陽の影 | 屈折と水際の反射 |
|---|---:|---:|---:|---|
| 通常 | 2倍 | 50% | 2048² | 従来方式 |
| 高画質 | 4倍 | 75% | 4096² | 対応機で DXR |

空を背景にした葉柄、風が収まった水面に映る電線、白線に落ちる木漏れ日で違いが分かりやすい。アノマロカリスの接写では、砂底に落ちる付属肢の影も見どころ。4倍 MSAA に対応しない GPU では主画面は2倍を維持し、反射と影の解像度を上げる。

**距離に応じた影**　高画質では、道路と砂底に影を落とすものの高さによって影の縁の幅が変わる。白線の上では枝葉の影が柔らかく広がり、小石や三葉虫の脚の影は足元に残る。影には DXR を使わないため、DXR 非対応機でも高画質で有効になる。

**水際の上下動と表面張力**　通常・高画質ともに起動時は両方オン。V で両方をまとめて切り替える。N で上下動を有効にしたまま表面張力を切り替える。タイトルに状態を表示する。C でしゃがんで崩れた縁石の近くの水面を叩き、波が届いたらスペースで一時停止すると比較しやすい。Q で画質を変更しても水際の設定は維持する。

DXR 1.1 と Shader Model 6.5 に対応する GPU では、高画質にするとタイトルに「DXR 屈折＋水際反射」と表示される。初回の切り替え時に光線を追う準備で少し待つことがある。浮上するアノマロカリスを斜めから眺めると、頭の後ろの砂底との距離をつかみやすい。縁石の脇でしゃがんで水面を叩くと、小石の上で葉の映り込みが切れ、隙間に空がのぞく。非対応機では高画質でも従来の屈折と反射を使う。対応機で水際の反射だけを従来方式に戻すには環境変数 `IGARAPE_NO_SHORE_DXR=1`、屈折と反射の両方を戻すには `IGARAPE_NO_DXR=1` を設定して起動する。

## 任意の表示計測

通常起動では記録しない。実際のディスプレイに出すときの値を取るには、exe のあるフォルダでコマンドプロンプトを開き、次の 3 行を実行する。ファイル名が違う場合は読み替える。

```bat
set "IGARAPE_FRAME_LOG=1"
Asase.exe > "%TEMP%\asase-display-%RANDOM%.csv"
set "IGARAPE_FRAME_LOG="
```

ウィンドウを最大化してしばらく歩き、接写、復帰を試してから閉じる。ログの `frame,` で始まる行を使う。最初の列は行種別、w と h はクライアント領域の実画素数。最大化時もタイトルバーやタスクバーの分だけ 3840 × 2160 より小さいことがある。

- `interval_ms` はアプリが描画を始めた時刻の間隔。最初のフレームと休止からの再開は 0。表示サイズが一定でウィンドウが前面にある区間を選び、サイズ変更や最小化をまたぐ値を混ぜない。
- `cpu_ms` は状態更新と描画命令の記録、`submit_ms` は提出から GPU 完了待ちと状態の確定まで。`gpu_ms` は GPU が命令列を実行した区間で、提出・待ち時間に含まれる。
- `present_ms` は垂直同期を指定した Present 呼び出しの所要時間。`status` はその戻り値。遮蔽などで 0 以外の行は別に扱う。これらから液晶が発光した瞬間や入力遅延は測れない。

## 開発用　屈折・反射の記録とシェーダーの更新

DXR 対応機の高画質の新規観察記録には `WATER_DXR`（屈折）、`WATERLINE`（水面をまたぐ形の投影）、`SHORE_DXR`（水際反射）と内蔵シェーダーの識別情報が入る。非対応機で高画質を記録する場合は `IGARAPE_NO_DXR=1` を明示する。再生は記録に従い、従来版の記録では従来方式を使う。DXR 必須の記録を非対応機で再生しようとした場合は停止する。

`WATER_DXR` があり `WATERLINE` のない旧記録は、修正前の投影と `underwater-v1.dxil` を組み合わせて再生する。現行の Windows 版は画質によらず `BANK_CONTACT` を記録し、縁石の水上部分を実寸で描く。`WATERLINE` のみで `BANK_CONTACT` のない屈折は `underwater-v2.dxil` で再生する。上下動のない記録では `BANK_CONTACT` 付きの屈折に `underwater-v3.dxil`、水際反射に `waterside-v1.dxil` を使う。上下動のみの記録では `underwater-v4.dxil` と `waterside-v2.dxil` を使う。版番号付きのファイルは下記の更新対象に含めない。

Windows 版「浅瀬」の新規観察では標準で `BANK_WAVES` と `BANK_MENISCUS` が両方入る。負荷や見た目の比較には `IGARAPE_BANK_FIXED=1` で水位固定、`IGARAPE_BANK_WAVES=1` 単独で上下動のみを選択できる。試作時の `IGARAPE_BANK_MENISCUS=1` は両方オンの指定として残す。固定指定が優先。再生時は記録を優先する。

距離に応じた影を使う新規の高画質記録には `SOLAR_DISC` が付く。影だけを従来に戻して比較する場合は観察時に `IGARAPE_FIXED_SHADOW=1` を追加。再生は記録の印を優先し、印がない場合は路面も屈折越しの砂底も従来方式を使う。表面張力のある旧記録用に `underwater-v5.dxil` を保持している。

開発時に限り Microsoft DXC v1.10.2611 を使う。通常のビルドは `assets/shore/dxr` のコンパイル済みプログラムを埋め込む。水中の材質、共有の風やレイアウトを変更した場合も `tests/shore_modules.sh windows` で生成ソースとバイナリの SHA-256 を照合する。更新するときは既存の Windows 実験環境と、保管済みの `target/windows-link/dxc-v1.10.2611/dxc.zip` を使う。配布アーカイブのハッシュは `stage-dxc.sh` が検査する。

```sh
# water09b は未使用の作業名に置き換える
tools/gpu/reflection-compile.sh water09b underwater
cd target/windows-link/Underwater-water09b
tail -n +2 compiler.txt | shasum -a 256 -c -
cd ../../..
# 生成ソースの変更を確認してから3点を一緒に更新する
cp target/windows-link/Underwater-water09b/{compiler.txt,fullscreen.dxil,underwater.dxil} assets/shore/dxr/
tests/shore_modules.sh windows
```

水際の反射を更新する場合は、同様に別の作業名で以下を実行する。水面の合成処理を含むため、共有コードの変更時は両方の検査結果を確認する。頂点シェーダーは屈折と共通。異なる場合は両方を再生成して差を確認する。

```sh
tools/gpu/reflection-compile.sh bank10d waterside
cd target/windows-link/Waterside-bank10d
tail -n +2 compiler.txt | shasum -a 256 -c -
cd ../../..
cmp target/windows-link/Waterside-bank10d/fullscreen.dxil assets/shore/dxr/fullscreen.dxil
cp target/windows-link/Waterside-bank10d/waterside.dxil assets/shore/dxr/
cp target/windows-link/Waterside-bank10d/compiler.txt assets/shore/dxr/waterside.txt
tests/shore_modules.sh windows
```

## 水際の整理後の記録と回帰検査

上下動と表面張力がともに有効で、水際を DXR で反射する新規記録には `BANK_SURFACE` が付く。これらの条件で印のない記録は `waterside-v3.dxil` を使う。反射の印は屈折のバイナリに影響しない。過去の記録のため、版番号のあるファイルは更新しない。

[水際の整理レポート](waterline-review.md) に検査範囲をまとめた。下記は同一の Windows 実験機を使う。初回は変更前に実行し、2回目は変更をビルドしてから実行する。ジョブ名は毎回未使用の名前にする。原画を全て Mac に取得するのは `--images` 指定時のみ。通常は原画を Windows に残し、ハッシュとログを取得する。

```sh
./project build windows asase
python3 -I -S -B tools/gpu/bank-regression.py run Bank-before01 --images
# 変更後
./project build windows asase
python3 -I -S -B tools/gpu/bank-regression.py run Bank-after01 --base target/Bank-before01
# 原画の追加取得、または転送の再開
python3 -I -S -B tools/gpu/bank-regression.py fetch Bank-after01 --images --base target/Bank-before01
# 保存済みの記録をオフラインで再照合
python3 -I -S -B tools/gpu/bank-regression.py review Bank-after01 --base target/Bank-before01
```

原画が手元にそろうと各フォルダに `index.html` を作る。画像差が出た場合もページを生成してから失敗を返す。異なる画質同士は同一の入力・挙動を要求し、絵は目視で比較する。変更前後の同じ画質同士は PNG の完全一致を要求する。描画条件は今回の反射プログラムの既知の変更だけを区別して表示する。GPU 時間は `gpu.csv` に保存する。負荷変動があるので自動合否には含めない。
