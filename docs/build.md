# 別の Mac でビルドする

リポジトリのルートで `./project help` を実行すると、目的ごとのコマンドが出る。まず「浅瀬」を手元で見るなら、以下の3行を使う。必要な環境は次節の表を参照。

```sh
./project doctor mac asase
./project build mac asase
target/release/asase
```

Finder から開く .app が欲しいときは `./project package mac asase`。最後に表示されるパスを使う。

## 初回の準備

| 目的 | 必要なもの | 追加する素材 |
|---|---|---|
| 共有コードの検査 | Rust、Cargo、ホストのリンカー | なし |
| 水槽 `igarape` | Mac、Apple のコマンドライン開発ツール | なし |
| 標本室 `specimen` | Mac 版は水槽と同じ。Windows 版は下記 | `assets/asase_cuticle.png` |
| 浅瀬 `asase` | 標本室と同じ | [PNG 11枚と事前計算5件](../README.md#git-lfs-素材の利用先) |
| Windows 向けビルド | Apple Silicon Mac、Windows GNU 用 Rust 標準ライブラリ、Zig 0.15.2、Python 3.11 以降 | アプリに従う |

Rust 1.94.1、Apple Silicon で検証。Mac 版を実際に描くには Metal 対応のログインセッションが必要。Mac のローカル検査にはヘッダを特定するため Python 3 も使う。外部 Rust クレートや pip パッケージ、Blender は不要。ビルドと検査はインストールを行わず、Cargo に `--locked --offline` を指定する。

**素材を用意する**　Git LFS が導入済みなら、クローン後に次を実行。標本室だけなら最後の行の代わりに `git lfs pull --include=assets/asase_cuticle.png` でもよい。完成したアプリには素材を埋め込む。

```sh
git lfs install --local
git lfs pull
```

**Windows を使うときだけ**　既に Zig 0.15.2 があれば、実行ファイルの絶対パスを環境変数 `ZIG` に指定できる。初めて用意する場合の手順は次の通り。Apple Silicon 用アーカイブを検証してから、リポジトリの外に置く。

```sh
rustup target add x86_64-pc-windows-gnu
(
    set -eu
    mkdir -p "$HOME/.local/opt"
    cd "$HOME/.local/opt"
    test ! -e zig-aarch64-macos-0.15.2
    file=$(mktemp zig-XXXXXXXX)
    curl -fSL https://ziglang.org/download/0.15.2/zig-aarch64-macos-0.15.2.tar.xz -o "$file"
    echo "3cc2bab367e185cdfb27501c4b30b1b0653c28d9f73df8dc91488e66ece5fa6b  $file" | shasum -a 256 -c -
    tar xf "$file"
)
./project doctor windows asase
```

明示した `ZIG` を優先し、未指定なら `$HOME/.local/opt/zig-aarch64-macos-0.15.2/zig` を使う。コンパイラは実験成果物を置く `target` から自動検出しない。Windows PC の開発環境も SSH 接続も、exe の作成には不要。

**以前の構成から移行する場合**　旧配置の `target/windows-link/stage6/zig-aarch64-macos-0.15.2` だけがある場合は、`lib` を含むディレクトリ全体を `$HOME/.local/opt/` の下へ移す。移動先が既にあれば上書きせず、`./project doctor windows asase` で採用されたパスを確認する。過去の実験スクリプトで旧パスを既定値にしている場合は、実行時に `ZIG="$HOME/.local/opt/zig-aarch64-macos-0.15.2/zig"` を環境変数として渡す。詳しくは[実験成果物の保存計画](experiment-storage.md)を参照。

## 目的ごとの入口

| コマンド | 確認できること・出力 |
|---|---|
| `./project doctor mac specimen` | ツールと素材の有無、未展開の LFS ポインタ。破損や事前計算の整合性は別途確認する |
| `./project check core` | 共有 Rust とメッシュ。画像もネイティブ描画も不要 |
| `./project check mac` | 水槽を含む Cargo テスト、Metal 側のヘッダ単独コンパイル、[事前計算の照合](bakes.md) |
| `./project check windows` | Python 検査、2本のクロスビルド、D3D12 側のヘッダ単独コンパイル。Mac 内で完結 |
| `./project gpu mac` | 浅瀬と標本室の実シェーダーと[リサイズ試験](shore-observation.md#解像度変更をまたぐ-gpu-リソースを検査する) |
| `./project gpu windows` | 同じ検査に加え、転送形式と非表示 Win32 ウィンドウの操作を実機で確認。鑑賞用の自動配置を設定した環境では、両方の合格後に exe を更新 |
| `./project build mac igarape` | `target/release/igarape`。アプリ名は `asase`、`specimen` にも変更可能 |
| `./project build windows asase` | `target/x86_64-pc-windows-gnu/release/asase.exe`。標本室は `specimen` |
| `./project package mac specimen` | 新しいフォルダにアドホック署名を検証した .app。公証は含まない |
| `./project package windows asase` | 1本の exe と操作説明だけを含む ZIP。展開検査後に ZIP の SHA-256 を隣に保存。exe は未署名 |

`./project` の中で **Windows に接続するのは `gpu windows` だけ**。[専用接続の準備](gpu-roadmap.md)と起動済みの sshd が必要。SSH 設定は `~/.ssh/igarape_config`、接続名は `igarape-gpu`。[専用の保存先](experiment-storage.md#段階5-windows-の実験領域)を準備し、`D:\Igarape\experiments` の実行別フォルダに exe を2本送信して残す。実画面での表示は含まない。両機種の GPU 検査ログは `target/windows-link/shaders-*/` に残る。[画像・挙動の比較](shore-observation.md)と[連続計測](windows-asase-results.md)は別途実行する。

配布物は `target/packages/` 以下に毎回別のフォルダを作る。公開や転送は行わない。Windows 版の照合は ZIP のあるフォルダで `shasum -a 256 -c *.zip.sha256`。操作は [浅瀬](windows-asase-release.md)・[標本室](windows-specimen-release.md) を参照。

## Windows で鑑賞する

普段のアカウントでは次の2本を開く。ショートカットのリンク先も固定できる。

- 浅瀬は `D:\Igarape-Apps\Asase.exe`
- 標本室は `D:\Igarape-Apps\Specimen.exe`

Windows で動作確認と鑑賞版の更新をまとめて行うときは、Mac で `./project gpu windows` を実行する。2本ともシェーダー、リソース寿命、非表示ウィンドウの検査を通過したときだけ、[自動配置処理](../tools/gpu/windows-apps.ps1)が実行される。アプリが使用中で更新できない場合は閉じてから再実行する。同じ内容の exe はそのまま残す。結果は検査ログと同じフォルダの `apps.log` で確認できる。ビルド、ZIP 化、個別の比較実験では更新されない。

自動配置はこの作業コピーで有効にした。別の環境では初期状態で無効。再設定時は [実験領域](experiment-storage.md#段階5-windows-の実験領域)と同じ専用アカウントで、別の物理フォルダ `D:\Igarape-Apps` を用意する。親からの継承を止め、専用アカウントを所有者にし、専用アカウント・SYSTEM・Administrators にフルコントロール、普段のローカルアカウント1人に読み取りと実行を許可する。4件ともフォルダ・サブフォルダ・ファイルに適用する。Mac 側で `git config --local igarape.windowsViewerSid` に普段のアカウントの SID を設定する。SID は普段のアカウントで `whoami /user` から確認できる。無効にするには `git config --local --unset igarape.windowsViewerSid` を使う。

実験用の `D:\Igarape` や専用ユーザーのプロファイルをエクスプローラーで開くときに「続行」を選ぶと、[アクセス許可が永続的に追加される](https://learn.microsoft.com/ja-jp/troubleshoot/windows-server/windows-security/dont-have-permission-access-folder)。鑑賞には上の2本を使う。検査・配置の過程で既存のアクセス許可を自動修復することはない。

## 既存の手順と機能フラグ

- `./build-app.sh` の従来の出力先、`--lightweight`、`--asase`、`--specimen` はそのまま使える。`tools/gpu/build-windows.sh` の既定は標本室。
- [Cargo](../Cargo.toml) の既定は `igarape`、`asase`、`specimen` の3機能。以前の `macos-apps` はこの3つを有効にする互換名。アプリの選択は機能、描画 API の選択はターゲットで決まる。例えば Mac で標本室だけなら `cargo build --locked --offline --release --no-default-features --features specimen --bin specimen`。`--bin` 単独では Cargo の既定機能が残る。
- [共通のビルド処理](../tools/build.sh)を観察、計測、素材作成でも使う。`CARGO_TARGET_DIR` を変えると実行ファイルの参照先と配布先も移る。検査ログや Zig のキャッシュは別管理。失敗を注入する [復旧試験](../tests/recovery.sh) は専用の出力先を使う。
