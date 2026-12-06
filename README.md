<div align="center">

<a id="top"></a>

<img alt="バナー" src="./public/readme_pic.avif" width="100%">

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./public/author_dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./public/author_light.svg">
    <img alt="アサネオン / Build With Antigravity" src="./public/author_light.svg" width="420">
  </picture>
</p>

<p align="center">
  <a href="https://github.com/AsaNeonSama/DH_Tool_JA/releases"><img src="https://img.shields.io/badge/Releases-Windows_EXE-1e6bff?style=flat-square" alt="Releases"></a>
  <a href="https://dh.asashishi.com/"><img src="https://img.shields.io/badge/Wiki-dh.asashishi.com-c8a45c?style=flat-square" alt="DH_Tool_JA ガイド Wiki"></a>
  <a href="#usage"><img src="https://img.shields.io/badge/Platform-Windows-0078d4?style=flat-square" alt="Windows"></a>
  <a href="#development"><img src="https://img.shields.io/badge/Language-Rust-dea584?style=flat-square" alt="Rust"></a>
  <a href="./assets/patches"><img src="https://img.shields.io/badge/Language-JavaScript-f7df1e?style=flat-square" alt="JavaScript"></a>
  <a href="https://frida.re/"><img src="https://img.shields.io/badge/Runtime-Frida-ef6456?style=flat-square" alt="Frida"></a>
  <a href="./LICENSE"><img src="https://img.shields.io/badge/License-DH__Tool__JA_Non--Commercial-e91e63?style=flat-square" alt="License"></a>
</p>

---

<p align="center">
  <a href="#notice"><img src="./public/icons/notice.svg" width="15" height="15" alt=""> ご利用上の注意</a> •
  <a href="#contents"><img src="./public/icons/package.svg" width="15" height="15" alt=""> 主な収録内容</a> •
  <a href="#voice-server"><img src="./public/icons/voice.svg" width="15" height="15" alt=""> 独自音声サーバーについて</a> •
  <a href="https://dh.asashishi.com/"><img src="./public/icons/rocket.svg" width="15" height="15" alt=""> 使い方</a> •
  <a href="#development"><img src="./public/icons/build.svg" width="15" height="15" alt=""> 開発・ビルド</a>
</p>

</div>

---

<a id="notice"></a>

## <img src="./public/icons/notice.svg" width="20" height="20" alt=""> ご利用上の注意

<table width="100%">
<thead>
  <tr>
    <th width="280" align="left">項目</th>
    <th colspan="2" align="left">詳細</th>
  </tr>
</thead>
<tbody>
  <tr>
    <td><img src="./public/icons/author.svg" width="16" height="16" alt=""> <b>作者</b></td>
    <td colspan="2">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="./public/author_dark.svg">
        <source media="(prefers-color-scheme: light)" srcset="./public/author_light.svg">
        <img alt="アサネオン / Build With Antigravity" src="./public/author_light.svg" width="280">
      </picture>
    </td>
  </tr>
  <tr>
    <td><img src="./public/icons/collaborators.svg" width="16" height="16" alt=""> <b>オリジナル品の協力者</b></td>
    <td align="center" width="460">
      <a href="https://x.com/0achad0">
        <img src="./public/collaborators/hinamon.png" width="56" height="56" alt="ひなもん"><br>
        <b>ひなもん</b>
      </a>
    </td>
    <td align="center" width="460">
      <img src="./public/collaborators/tomatin.png" width="56" height="56" alt="とまとざうるす"><br>
      <b>とまとざうるす</b>
    </td>
  </tr>
  <tr>
    <td><img src="./public/icons/license.svg" width="16" height="16" alt=""> <b>ライセンス</b></td>
    <td colspan="2"><a href="./LICENSE"><b>DH_Tool_JA Custom Source-Available Non-Commercial License</b></a></td>
  </tr>
</tbody>
</table>

> [!IMPORTANT]
> **注記**：本ソフトウェアのパッケージ内には本ライセンスが含まれています。ソフトウェア本体のみを配布する場合、本ライセンスを別途配布する必要はありません。ダウンロードした時点で、本ライセンスの内容を承知し同意したものとみなされます。
>
> 本アプリはすべてがオリジナルではなく、「狂人モード」など、プレイヤーコミュニティによって作成された公開ファイルの一部を使用しています。ライセンスに記載の通り、本アプリではこれらに一部の改変および統合を行っています。権利者の方が必要と判断された場合は、クレジット表記または削除に対応いたしますので、本プロジェクトのメンテナーまでご連絡ください。

<p align="right"><sub><a href="#top"><img src="./public/icons/arrow-up.svg" width="13" height="13" alt=""> トップへ戻る</a></sub></p>

<a id="contents"></a>

## <img src="./public/icons/package.svg" width="20" height="20" alt=""> 主な収録内容

### <img src="./public/icons/client.svg" width="18" height="18" alt=""> `DH_ClientLauncher.exe`

<table width="100%">
<thead>
  <tr>
    <th width="26%" align="left">機能</th>
    <th width="74%" align="left">内容</th>
  </tr>
</thead>
<tbody>
  <tr>
    <td><img src="./public/icons/voice.svg" width="16" height="16" alt=""> <b>独自音声クライアント</b></td>
    <td>独自音声サーバー用のクライアント機能。</td>
  </tr>
  <tr>
    <td><img src="./public/icons/fix.svg" width="16" height="16" alt=""> <b>再接続・ポート不具合修正</b></td>
    <td>ゲーム標準の切断後再接続に失敗する不具合の修正、およびサーバー連続開局時にポートを変更して起動し直す必要があった問題の修正。</td>
  </tr>
  <tr>
    <td><img src="./public/icons/console.svg" width="16" height="16" alt=""> <b>UE コンソール有効化</b></td>
    <td>UE コンソール有効化プログラム。読み込み後、<kbd>F10</kbd> キーから <code>open &lt;ip&gt;:&lt;port&gt;</code> コマンドで対象サーバーへ素早く接続可能（詳細は <a href="./assets/client_fix/client_console/COMMANDS.md">COMMANDS.md</a> を参照）。</td>
  </tr>
  <tr>
    <td><img src="./public/icons/spell.svg" width="16" height="16" alt=""> <b>クライアント PAK MOD 管理</b></td>
    <td>「MOD管理」タブから新スキル等のクライアント必須 PAK MOD をワンクリックでダウンロード・SHA-512 整合性検証・更新・削除可能。<code>DreadHunger\Content\Paks\~dh_tool_mods</code> へ自動隔離配置し、ランチャー内蔵の検証済み公式署名から <code>.sig</code> を自動生成します。</td>
  </tr>
</tbody>
</table>

### <img src="./public/icons/server.svg" width="18" height="18" alt=""> `DH_ServerLauncher.exe`

<table width="100%">
<thead>
  <tr>
    <th width="26%" align="left">機能</th>
    <th width="74%" align="left">内容</th>
  </tr>
</thead>
<tbody>
  <tr>
    <td><img src="./public/icons/voice.svg" width="16" height="16" alt=""> <b>独自音声サーバー</b></td>
    <td>独自音声サーバー用のサーバー側機能。</td>
  </tr>
  <tr>
    <td><img src="./public/icons/mods.svg" width="16" height="16" alt=""> <b>サーバー単体 MOD 各種</b></td>
    <td>サーバー側のみの読み込みで利用できる複数の実用系・バラエティ系 MOD（詳細はソフトウェア内部を参照）。</td>
  </tr>
  <tr>
    <td><img src="./public/icons/spell.svg" width="16" height="16" alt=""> <b>新スキルコンテンツ MOD</b></td>
    <td><code>DH_ClientLauncher.exe</code> の「MOD管理」タブから導入できるクライアント PAK MOD と連携して動作する新スキルコンテンツ MOD。</td>
  </tr>
  <tr>
    <td><img src="./public/icons/shield.svg" width="16" height="16" alt=""> <b>デフォルト読み込み MOD</b></td>
    <td>デフォルトで自動読み込みされるゲーム進行補助 MOD（ネットワーク接続強化、スペルチャージ修正、食人鬼の登攀能力強化、プレイヤー切断通知）。</td>
  </tr>
</tbody>
</table>

<p align="right"><sub><a href="#top"><img src="./public/icons/arrow-up.svg" width="13" height="13" alt=""> トップへ戻る</a></sub></p>

<a id="voice-server"></a>

## <img src="./public/icons/voice.svg" width="20" height="20" alt=""> 独自音声サーバーについて

> [!NOTE]
> 公式の音声サービスは現在 **EOS（Epic Online Services）** を経由していますが、将来的に提供終了となる可能性があります。
> 本機能はその終了後に備えた代替選択肢であり、公式サービスが停止していない場合は使用しなくても構いません。なお、本機能は現在もさらなる改善およびテストを進めている段階です。

<p align="right"><sub><a href="#top"><img src="./public/icons/arrow-up.svg" width="13" height="13" alt=""> トップへ戻る</a></sub></p>

<a id="usage"></a>

## <img src="./public/icons/rocket.svg" width="20" height="20" alt=""> 使い方

導入手順（スクリーンショット付き）、旧コミュニティ版 MOD の確認・復元、セキュリティ警告の対処法、収録 MOD・新呪文一覧、F10 コンソールコマンドなどの詳細は、ガイド Wiki をご覧ください。

> [!TIP]
> **DH_Tool_JA ガイド Wiki**：[https://dh.asashishi.com/](https://dh.asashishi.com/)

<p align="right"><sub><a href="#top"><img src="./public/icons/arrow-up.svg" width="13" height="13" alt=""> トップへ戻る</a></sub></p>

<a id="development"></a>

## <img src="./public/icons/build.svg" width="20" height="20" alt=""> 開発・ビルド

> [!NOTE]
> `.cargo/config.toml`（静的 CRT `+crt-static` 設定）を確実に適用するため、すべての `cargo` コマンドは **リポジトリルート（Cargo Workspace ルート）** で実行してください。

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release -p dh-client-eos-fix
cargo build --release -p dh-server-voice -p dh-client-voice
cargo build --release -p dh-server-launcher -p dh-client-launcher
```

<p align="right"><sub><a href="#top"><img src="./public/icons/arrow-up.svg" width="13" height="13" alt=""> トップへ戻る</a></sub></p>

---

<div align="center">

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./public/author_dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./public/author_light.svg">
    <img alt="アサネオン / Build With Antigravity" src="./public/author_light.svg" width="300">
  </picture>
</p>

<sub><a href="./LICENSE">DH_Tool_JA Custom Source-Available Non-Commercial License</a></sub>

</div>
