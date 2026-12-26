/**
 * @fileoverview ブック全ページ定義・js/catalog.js からの動的ページネーション・表紙／本文 DOM 生成。
 */
(function (root) {
  "use strict";

  /* ===================================================================
     1. 依存モジュール参照
     =================================================================== */

  const NS = (root.DHWiki = root.DHWiki || {});
  const PAGE_LIMITS = NS.CONSTS.PAGE_LIMITS;
  const LINKS = NS.CONSTS.LINKS;
  const {
    el,
    extLink,
    rich,
    rp,
    rlist,
    makeZoomBadge,
    plate,
    copyBtn,
    chunk,
    numRange,
    pad2,
    buildEntry,
  } = NS.dom;
  const applyParchmentVariation = NS.parchment.applyParchmentVariation;

  /* ===================================================================
     2. ページ定義構築・DOM 生成関数
     =================================================================== */

  /**
   * 全ページ配列と章インデックスを構築する。
   */
  function buildBook(chapterTabsEl) {
    const data = window.DH_WIKI_CATALOG || {};
    const version = (data.meta && data.meta.version) || "v2.2.0";
    const commandsUrl =
      (data.meta && data.meta.commandsDocUrl) ||
      "https://github.com/AsaNeonSama/DH_Tool_JA/blob/main/assets/client_fix/client_console/COMMANDS.md";

    const clientOptions = data.clientOptions || [];
    const pakMods = data.pakMods || [];
    const spells = data.customSpells || [];
    const linked = data.linkedServerMods || [];
    const defaults = data.defaultPatches || [];
    const practical = data.practicalMods || [];
    const fun = data.funMods || [];
    const admins = data.serverAdminFeatures || [];
    const commands = data.consoleCommands || [];

    const list = [];
    const tocEntries = [];

    /**
     * 本文ページを登録する。
     * @param {Object} def ページ定義
     * @returns {number} 割り当てられたページ番号 (1..)
     */
    function addPage(def) {
      const pageNo = list.length + 1;
      def.pageNo = pageNo;
      list.push(def);
      return pageNo;
    }

    // p.01: 目次
    addPage({
      id: "toc",
      chapter: "toc",
      runningEn: "Table of Contents",
      runningJp: "目次",
      render: function () {
        const frag = document.createDocumentFragment();
        frag.appendChild(el("span", "p-kicker", "Expedition Handbook — " + version));
        frag.appendChild(el("h1", "p-h1", "目次"));
        frag.appendChild(rp("読みたい項目をクリックすると、そのページへ直接めくれます。", "p-lead"));

        const groups = [];
        const groupMap = new Map();
        for (let i = 0; i < tocEntries.length; i += 1) {
          const e = tocEntries[i];
          let g = groupMap.get(e.group);
          if (!g) {
            g = { label: e.group, rows: [] };
            groupMap.set(e.group, g);
            groups.push(g);
          }
          g.rows.push(e);
        }

        const tocFill = el("div", "page-fill");
        for (let i = 0; i < groups.length; i += 1) {
          const box = el("div", "toc-book-group");
          box.appendChild(el("div", "toc-book-chap", groups[i].label));
          for (let j = 0; j < groups[i].rows.length; j += 1) {
            const row = groups[i].rows[j];
            const btn = el("button", "toc-book-row");
            btn.type = "button";
            btn.setAttribute("data-goto-page", String(row.pageNo));
            btn.appendChild(el("span", "", row.title));
            btn.appendChild(el("span", "toc-book-dots"));
            btn.appendChild(el("span", "toc-book-pg", "p." + pad2(row.pageNo)));
            box.appendChild(btn);
          }
          tocFill.appendChild(box);
        }
        frag.appendChild(tocFill);

        const ext = el("div", "toc-ext-links");
        ext.appendChild(extLink(LINKS.releases, "GitHub Releases ↗"));
        ext.appendChild(extLink(LINKS.repo, "ソースコード ↗"));
        ext.appendChild(extLink(commandsUrl, "F10 コマンド完全版 ↗"));
        ext.appendChild(extLink(LINKS.license, "ライセンス ↗"));
        frag.appendChild(ext);
        return frag;
      },
    });

    // p.02: 目的別クイック案内（目次と同じ見開きに収め、I. 使い方を p.03 左ページから開始）
    addPage({
      id: "quickstart",
      chapter: "toc",
      runningEn: "Quick Start",
      runningJp: "はじめに・目的別案内",
      render: function () {
        const frag = document.createDocumentFragment();
        frag.appendChild(el("span", "p-kicker", "At a Glance"));
        frag.appendChild(el("h1", "p-h1", "目的別クイック案内"));
        frag.appendChild(rp("初めての方は、当てはまる項目をクリックすると必要なページへすぐ移動できます。", "p-lead"));

        const grid = el("div", "qs-grid");
        const cards = [
          {
            title: "部屋に参加して遊ぶだけの方",
            pg: "p.03〜",
            target: "usage",
            desc: "`DH_ClientLauncher.exe` だけ入れれば OK。再接続バグ修正・F10 コンソール・PAK MOD の導入まで 3 分で完了します。",
          },
          {
            title: "サーバーを立ててホストする方",
            pg: "p.06〜",
            target: "place-server",
            desc: "`DH_ServerLauncher.exe` を `WindowsServer\\` へ配置。旧コミュニティ版 MOD が残っている場合は復元手順（p.07〜08）も要確認です。",
          },
          {
            title: "「安全ではない」と警告が出て保存できない",
            pg: "p.11〜",
            target: "security",
            desc: "個人制作で企業の電子署名がないため表示されます。Edge でそのまま保存する 2 ステップを画像つきで解説しています。",
          },
          {
            title: "通信の中身・個人情報が気になる方",
            pg: "p.13〜",
            target: "privacy",
            desc: "アカウント情報や利用履歴は一切収集しません。コード上で発生する全 5 種類の通信先をすべて公開しています。",
          },
          {
            title: "収録 MOD・新呪文 " + spells.length + " 種の効果を見たい",
            pg: "p.15〜",
            target: "features",
            desc: "新呪文・クエスト日本語化・旧広漠マップ・実用系 " + practical.length + " 種・バラエティ " + fun.length + " 種・F10 コマンド早見表をまとめて確認できます。",
          },
        ];
        for (let i = 0; i < cards.length; i += 1) {
          const c = cards[i];
          const btn = el("button", "qs-card");
          btn.type = "button";
          btn.setAttribute("data-goto-id", c.target);
          const top = el("div", "qs-card-top");
          top.appendChild(el("span", "qs-card-title", c.title));
          top.appendChild(el("span", "qs-card-pg", c.pg + " ›"));
          btn.appendChild(top);
          const desc = el("span", "qs-card-desc");
          desc.appendChild(rich(c.desc));
          btn.appendChild(desc);
          grid.appendChild(btn);
        }
        frag.appendChild(grid);

        const tip = el("div", "p-note page-bottom");
        tip.appendChild(el("span", "p-note-title", "このガイドの操作方法"));
        tip.appendChild(rp("ページの **右下／左下角クリック**・[[←]] [[→]] キー・上部の章タブからめくれます。掲載スクリーンショットはすべて **クリックで拡大表示** できます。"));
        frag.appendChild(tip);
        return frag;
      },
    });

    // p.03: Chapter I はじめに（必ず左・奇数ページから開始）
    const pUsage = addPage({
      id: "usage",
      chapter: "usage",
      runningEn: "Chapter I — Voyage Guide",
      runningJp: "使い方・はじめに",
      render: function () {
        const frag = document.createDocumentFragment();
        frag.appendChild(el("span", "p-kicker", "Chapter I"));
        frag.appendChild(el("h1", "p-h1", "使い方・導入手順"));
        frag.appendChild(rp("ZIP の解凍や面倒なファイル差し替えはありません。Windows（Steam 版）で 3 分ほどあればすぐに遊べます。", "p-lead"));
        frag.appendChild(el("h2", "p-h2", "どっちの EXE を使えばいい？"));

        const cBox = el("div", "p-box");
        cBox.appendChild(el("span", "p-box-label", "参加するプレイヤー全員"));
        cBox.appendChild(el("h3", "", "クライアントランチャー"));
        cBox.appendChild(el("span", "mono", "DH_ClientLauncher.exe"));
        cBox.appendChild(rlist([
          "普段のゲーム起動用（**Steam を起動した状態で**使います）",
          "切断後の再接続バグ修正・[[F10]] コンソールを自動有効化",
          "新呪文などの PAK MOD をワンクリック導入",
          "置く場所：`Dread Hunger\\` 直下",
        ]));
        const sBox = el("div", "p-box");
        sBox.appendChild(el("span", "p-box-label", "部屋を立てるホストだけ"));
        sBox.appendChild(el("h3", "", "サーバーランチャー"));
        sBox.appendChild(el("span", "mono", "DH_ServerLauncher.exe"));
        sBox.appendChild(rlist([
          "専用サーバーを立ててマップ・ルール・MOD を選ぶ用",
          "20 種以上の MOD を画面からチェックするだけ",
          "試合終了後の自動再起動・アプリ内管理コンソールつき",
          "置く場所：`Dread Hunger\\WindowsServer\\` 直下",
        ]));

        const boxes = el("div", "page-stack");
        boxes.appendChild(cBox);
        boxes.appendChild(sBox);
        frag.appendChild(boxes);

        const note = el("div", "p-note");
        note.style.marginTop = "clamp(10px, 1.8vh, 22px)";
        note.appendChild(rp("サーバーに入るだけの人は `DH_ClientLauncher.exe` だけで OK！ 実用系・バラエティ系 MOD だけの部屋なら原版からも入れますが、再接続修正や新呪文・クエスト日本語化を使う場合は参加者もランチャーから起動してください。"));
        frag.appendChild(note);
        return frag;
      },
    });
    tocEntries.push({ group: "I. 使い方・導入手順", title: "どっちの EXE を使う？", pageNo: pUsage });

    // p.04: Step 01 ダウンロード ＆ Step 02 フォルダを開く
    const pStep1 = addPage({
      id: "download",
      chapter: "usage",
      runningEn: "Chapter I — Step 01 & 02",
      runningJp: "ダウンロード・フォルダ",
      render: function () {
        const frag = document.createDocumentFragment();
        frag.appendChild(el("span", "step-badge", "STEP 01"));
        frag.appendChild(el("h1", "p-h1", "ダウンロード ＆ フォルダを開く"));

        const p1 = el("p");
        p1.appendChild(document.createTextNode("配布元の "));
        p1.appendChild(extLink(LINKS.releases, "GitHub Releases ページ"));
        p1.appendChild(document.createTextNode(" を開き、最新リリースの "));
        p1.appendChild(el("strong", "", "Assets"));
        p1.appendChild(document.createTextNode(" から必要な "));
        p1.appendChild(el("code", "", ".exe"));
        p1.appendChild(document.createTextNode(" をそのまま保存します（ZIP 解凍不要・Windows 64-bit Steam 版対応）。"));
        frag.appendChild(p1);

        const box = el("div", "p-box");
        box.appendChild(rlist([
          "**参加のみの方**：`DH_ClientLauncher.exe`",
          "**ホストをする方**：`DH_ClientLauncher.exe` と `DH_ServerLauncher.exe` の両方",
        ]));
        frag.appendChild(box);

        const warn = el("div", "p-note");
        const wp = el("p");
        wp.appendChild(document.createTextNode("警告が出た場合は "));
        const jb = el("button", "jump-link", "第 II 章：安全警告の対処手順");
        jb.type = "button";
        jb.setAttribute("data-goto-id", "security");
        wp.appendChild(jb);
        wp.appendChild(document.createTextNode(" を見てそのまま保存してください。"));
        warn.appendChild(wp);
        frag.appendChild(warn);

        frag.appendChild(el("h2", "p-h2", "STEP 02 — ゲームのフォルダを開く"));
        frag.appendChild(rp("Steam ライブラリで **Dread Hunger** を右クリック → **「管理」→「ローカルファイルを閲覧」** でルートフォルダを開きます。"));
        const p4Zone = el("div", "plate-zone");
        p4Zone.appendChild(plate({
          src: "./public/steam_ローカルファイル閲覧.png",
          w: 951,
          h: 654,
          cls: "is-medium",
          cap: "Steam ライブラリ → 右クリック「管理」→「ローカルファイルを閲覧」",
          caption: "`.exe` 本体はこのフォルダ構成どおりに配置してください（ショートカット起動は可・クリックで拡大）。",
        }));
        frag.appendChild(p4Zone);
        return frag;
      },
    });
    tocEntries.push({ group: "I. 使い方・導入手順", title: "01. ダウンロード ／ 02. フォルダを開く", pageNo: pStep1 });

    // p.05: Step 03 配置場所（クライアント）
    const pPlace = addPage({
      id: "place-client",
      chapter: "usage",
      runningEn: "Chapter I — Step 03",
      runningJp: "配置場所（クライアント）",
      render: function () {
        const frag = document.createDocumentFragment();
        frag.appendChild(el("span", "step-badge", "STEP 03 — CLIENT"));
        frag.appendChild(el("h1", "p-h1", "クライアントの配置場所"));
        frag.appendChild(rp("`DH_ClientLauncher.exe` を **`Dread Hunger\\` フォルダ直下**（`DreadHunger.exe` と同じ場所）に入れます。", "plate-intro"));
        const p5Zone = el("div", "plate-zone");
        p5Zone.appendChild(plate({
          src: "./public/配置位置_クライアント.png",
          w: 1122,
          h: 686,
          cls: "is-hero",
          cap: "クライアント配置例：Dread Hunger フォルダ直下",
          caption: "`DreadHunger.exe` と同じ階層に並べます（クリックで拡大）。",
        }));
        frag.appendChild(p5Zone);
        frag.appendChild(rp("初回起動時に設定ファイル `launcher_config.json` が同じ場所へ自動生成されます。", "p-note plate-foot page-bottom"));
        return frag;
      },
    });
    tocEntries.push({ group: "I. 使い方・導入手順", title: "03. EXE の配置場所（両端）", pageNo: pPlace });

    // p.06: Step 03 配置場所（サーバー）
    addPage({
      id: "place-server",
      chapter: "usage",
      runningEn: "Chapter I — Step 03",
      runningJp: "配置場所（サーバー）",
      render: function () {
        const frag = document.createDocumentFragment();
        frag.appendChild(el("span", "step-badge", "STEP 03 — SERVER"));
        frag.appendChild(el("h1", "p-h1", "サーバーの配置場所"));
        frag.appendChild(rp("部屋を立てるホストは、`DH_ServerLauncher.exe` を **`Dread Hunger\\WindowsServer\\` 直下**（`DreadHungerServer.exe` と同じ場所）に入れます。", "plate-intro"));
        const p6Zone = el("div", "plate-zone");
        p6Zone.appendChild(plate({
          src: "./public/配置位置_サーバー.png",
          w: 1122,
          h: 686,
          cls: "is-hero",
          cap: "サーバー配置例：Dread Hunger\\WindowsServer 直下",
          caption: "`DreadHungerServer.exe` と同じ階層に置きます（クリックで拡大）。",
        }));
        frag.appendChild(p6Zone);
        frag.appendChild(rp("サーバーを動かすと `patch_runtime_*.log` が作成されますが、直近 **3 試合分のみ保持** して古いログは自動削除されます。", "p-note plate-foot page-bottom"));
        return frag;
      },
    });

    // p.07: 旧 MOD の確認（OK / NG + .pdb 説明）
    const pLegacy = addPage({
      id: "legacy",
      chapter: "usage",
      runningEn: "Chapter I — Important",
      runningJp: "旧 MOD サーバーの注意点",
      render: function () {
        const frag = document.createDocumentFragment();
        frag.appendChild(el("span", "p-kicker", "Host Notice"));
        frag.appendChild(el("h1", "p-h1", "旧コミュニティ版 MOD の注意"));
        frag.appendChild(rp("`WindowsServer\\DreadHunger\\Binaries\\Win64\\` に昔の `Patches`・`frida.dll`・`frida.config`・`patched.exe` が残っていると、**古い仕組みと競合してクラッシュします。**"));

        const pdbNote = el("div", "p-note is-ok");
        pdbNote.appendChild(rp("**`DreadHungerServer-Win64-Shipping.pdb` は、あってもなくても問題なく動作します。**（Steam 復元は `.pdb` 込み 4 ファイル、簡易 ZIP は 3 ファイルでどちらも正常です）"));
        frag.appendChild(pdbNote);

        const cmpFill = el("div", "plate-zone");
        cmpFill.appendChild(plate({
          src: "./public/正常例_公式オリジナルファイル.png",
          w: 1120,
          h: 685,
          cls: "is-ok is-pair",
          prefixCls: "ok-label",
          prefixText: "OK（正常例）：",
          cap: "正常例：公式オリジナル構成（.pdb の有無は問わない）",
          caption: "基本 3 ファイルのみ（`.pdb` は有無どちらでも OK）",
        }));
        cmpFill.appendChild(plate({
          src: "./public/非対応例_旧コミュニティMOD構成.png",
          w: 1120,
          h: 685,
          cls: "is-ng is-pair",
          prefixCls: "ng-label",
          prefixText: "NG（旧 MOD 混在）：",
          cap: "非対応例：Patches や frida.dll 等が残っている状態",
          caption: "`Patches`・`frida.dll` 等が残っている → 右ページの手順で復元",
        }));
        frag.appendChild(cmpFill);
        return frag;
      },
    });
    tocEntries.push({ group: "I. 使い方・導入手順", title: "【ホスト重要】旧 MOD の確認と復元", pageNo: pLegacy });

    // p.08: 公式ファイルへ戻す手順
    addPage({
      id: "restore",
      chapter: "usage",
      runningEn: "Chapter I — Restore",
      runningJp: "公式ファイルへの復元",
      render: function () {
        const frag = document.createDocumentFragment();
        frag.appendChild(el("span", "p-kicker", "Recovery Guide"));
        frag.appendChild(el("h1", "p-h1", "公式オリジナルへ戻す手順"));
        frag.appendChild(rp("念のため既存の `Win64` フォルダを別場所へバックアップしたうえで、次のどちらかで復元します（`.pdb` の有無は問いません）。"));

        const mA = el("div", "p-box");
        mA.appendChild(el("span", "p-box-label", "方法 A（おすすめ・確実）"));
        mA.appendChild(el("h3", "", "Steam の整合性チェックで復元"));
        mA.appendChild(rp("**前提：先に `WindowsServer\\DreadHunger\\Binaries\\Win64` フォルダを丸ごと削除してください**（残った旧 MOD ファイルは整合性チェックでは消えません）。その後、Steam で Dread Hunger を右クリック →「プロパティ」→「インストール済みファイル」→ **「ゲームファイルの整合性を確認」** を実行します（`.pdb` を含む 4 ファイルが戻ります）。"));
        frag.appendChild(mA);

        const mB = el("div", "p-box");
        mB.appendChild(el("span", "p-box-label", "方法 B（かんたん・約 37.3 MB）"));
        mB.appendChild(el("h3", "", "簡易ダウンロード ZIP を使う"));
        const mp = el("p");
        mp.appendChild(rich("`Win64` フォルダ内を空にしてから "));
        mp.appendChild(extLink(LINKS.vanillaZip, "公式オリジナルサーバーファイル（Google Drive）"));
        mp.appendChild(rich(" を解凍し、中の 3 ファイル（`.pdb` なし・そのまま動作可）を入れます。下のような画面が出たら青い **「エラーを無視してダウンロード」** を押してください。"));
        mB.appendChild(mp);
        frag.appendChild(mB);

        const p8Zone = el("div", "plate-zone");
        p8Zone.appendChild(plate({
          src: "./public/公式オリジナルファイル_ダウンロード手順.png",
          w: 1040,
          h: 636,
          cls: "is-medium",
          cap: "Google Drive の確認画面：「エラーを無視してダウンロード」をクリック",
          caption: "サイズ上限によりスキャン省略の確認が出ますが、青いボタンから保存できます。",
        }));
        frag.appendChild(p8Zone);
        return frag;
      },
    });

    // p.09: Step 04 起動と接続
    const pLaunch = addPage({
      id: "launch",
      chapter: "usage",
      runningEn: "Chapter I — Step 04",
      runningJp: "起動・MOD導入・接続",
      render: function () {
        const frag = document.createDocumentFragment();
        frag.appendChild(el("span", "step-badge", "STEP 04"));
        frag.appendChild(el("h1", "p-h1", "起動・MOD導入・接続"));
        frag.appendChild(rlist([
          "**Steam を起動した状態**で `DH_ClientLauncher.exe` を開きます。",
          "新呪文・クエスト日本語化・旧広漠マップを使う場合は、**「MOD管理」**タブからワンクリックでダウンロードします（配置や `.sig` 署名作成はすべて自動）。",
          "**「起動・設定」**タブで **「ゲーム起動」** を押します（既定の EOS修復・UEデバッグコンソールは ON のままで OK）。",
          "ホストは `DH_ServerLauncher.exe` でマップ・ルール・MOD を選んで起動します（既定ポート：`7895` / `7897`）。",
          "ゲーム内の「出航」または [[F10]] コンソールから接続します。",
        ], true));

        const connBox = el("div", "p-box");
        connBox.style.marginTop = "clamp(12px, 2vh, 24px)";
        connBox.appendChild(el("span", "p-box-label", "接続入力の例（クリックでコピー）"));
        const row = el("div", "copy-row");
        row.appendChild(copyBtn("127.0.0.1:7895", "127.0.0.1:7895"));
        row.appendChild(copyBtn("open 127.0.0.1:7895", "open 127.0.0.1:7895"));
        connBox.appendChild(row);

        const ul = el("ul");
        const l1 = el("li");
        l1.appendChild(rich("**自分の PC の部屋に入る（ローカル）**：`127.0.0.1:<表示ポート>`"));
        const l2 = el("li");
        l2.appendChild(extLink(LINKS.hamachi, "Hamachi"));
        l2.appendChild(rich(" **で遊ぶ**：ホストの Hamachi IP（`25.x.x.x`）＋ ポート番号"));
        const l3 = el("li");
        l3.appendChild(rich("**ロビー全員で同時移動**：ロビーのホストが [[F10]] → `open <IP>:<ポート>` と打つと、クルー全員がはぐれず一緒に入室できます。"));
        ul.appendChild(l1);
        ul.appendChild(l2);
        ul.appendChild(l3);
        connBox.appendChild(ul);
        frag.appendChild(connBox);
        return frag;
      },
    });
    tocEntries.push({ group: "I. 使い方・導入手順", title: "04. 起動・接続 ／ 05. アップデート", pageNo: pLaunch });

    // p.10: Step 05 アップデート & FAQ
    addPage({
      id: "update",
      chapter: "usage",
      runningEn: "Chapter I — Step 05",
      runningJp: "アップデート・FAQ",
      render: function () {
        const frag = document.createDocumentFragment();
        frag.appendChild(el("span", "step-badge", "STEP 05"));
        frag.appendChild(el("h1", "p-h1", "アップデート方法"));
        frag.appendChild(rp("両ランチャー右下の **「更新確認」** ボタンから、最新の **正式版（Release）** と開発中の **テスト版（Pre-Release）** を確認できます。"));
        frag.appendChild(rp("そのままボタンひとつでダウンロード → 改ざんチェック（SHA-256）→ 自動再起動まで完了します。PAK MOD に更新がある場合は「MOD管理」タブから再ダウンロードしてください。"));

        frag.appendChild(el("h2", "p-h2", "困ったときは（よくある質問）"));
        const faqFill = el("div", "page-stack");
        const q1 = el("div", "p-box");
        q1.appendChild(el("h3", "", "Q. Steam が起動していないと出た"));
        q1.appendChild(rp("案内の「Steam を起動する」を押すか、手動で Steam にログインしてから「ゲーム起動」を押してください。"));
        faqFill.appendChild(q1);

        const q2 = el("div", "p-box");
        q2.appendChild(el("h3", "", "Q. 新呪文がロビーの馬車に出てこない"));
        q2.appendChild(rp("新呪文は**ロビーにある馬車**から選択・装備します。表示されない場合はクライアント「MOD管理」タブで `DH_TotemSpells_Client_p.pak` が検証済みか確認し、サーバー側でも「カスタムスペル」を ON にしてください。"));
        faqFill.appendChild(q2);

        const q3 = el("div", "p-box");
        q3.appendChild(el("h3", "", "Q. 2 試合目のポート番号が変わった"));
        q3.appendChild(rp("既定では連続開局トラブル防止のため `7895` と `7897` を交互に切替えます。固定したい場合はサーバー「基本設定」タブで切替を OFF にしてください。"));
        faqFill.appendChild(q3);
        frag.appendChild(faqFill);
        return frag;
      },
    });

    // p.11: Chapter II 安全警告の理由
    const pSecurity = addPage({
      id: "security",
      chapter: "security",
      runningEn: "Chapter II — Security Notice",
      runningJp: "なぜ警告が出るのか",
      render: function () {
        const frag = document.createDocumentFragment();
        frag.appendChild(el("span", "p-kicker", "Chapter II"));
        frag.appendChild(el("h1", "p-h1", "なぜ「安全ではない」と警告が出るの？"));
        frag.appendChild(rp("ダウンロード時や初回起動時に警告が出ますが、ウイルスだからではなく **個人制作のソフトに共通する仕組み** によるものです。", "p-lead"));

        const r1 = el("div", "p-box");
        r1.appendChild(el("span", "p-box-label", "理由 1（いちばん大きい原因）"));
        r1.appendChild(el("h3", "", "個人制作で「企業の電子署名」がない"));
        r1.appendChild(rp("本ツールは非商用の個人制作のため、企業向けの高額な電子署名（コードサイニング証明書）を取得していません。Windows やブラウザは **「発行元：不明」かつ「ダウンロード人数が少ない `.exe`」** を見ると、中身が安全でも自動で警告を出します。"));
        const r2 = el("div", "p-box");
        r2.appendChild(el("span", "p-box-label", "理由 2（MOD ツール共通の性質）"));
        r2.appendChild(el("h3", "", "起動中のゲームへ MOD を読み込む"));
        r2.appendChild(rp("ゲーム本体のファイルを壊さないよう、起動時のメモリ上へ修正パッチや MOD を読み込む方式をとっています。セキュリティソフトによっては「別アプリにパッチを当てる動作」自体を警戒し、誤検知することがあります。"));

        const secFill = el("div", "page-stack");
        secFill.appendChild(r1);
        secFill.appendChild(r2);
        frag.appendChild(secFill);

        const ok = el("div", "p-note is-ok");
        ok.style.marginTop = "clamp(12px, 2vh, 24px)";
        ok.appendChild(el("span", "p-note-title", "安心して使うための 3 つのチェック"));
        const ul = el("ul");
        const i1 = el("li");
        i1.appendChild(document.createTextNode("必ず配布元の "));
        i1.appendChild(extLink(LINKS.releases, "GitHub Releases"));
        i1.appendChild(document.createTextNode(" から取得する（再配布ファイルは使わない）"));
        const i2 = el("li");
        i2.appendChild(rich("ソースコードは GitHub で公開済みで、誰でも処理内容を確認できる"));
        const i3 = el("li");
        i3.appendChild(rich("更新は **SHA-256**、PAK MOD は **SHA-512** で改ざんを自動チェック"));
        ul.appendChild(i1);
        ul.appendChild(i2);
        ul.appendChild(i3);
        ok.appendChild(ul);
        frag.appendChild(ok);
        return frag;
      },
    });
    tocEntries.push({ group: "II. 安全警告について", title: "警告が出る理由 ／ 安心チェック", pageNo: pSecurity });

    // p.12: Edge / Windows / Chrome 対処法
    const pEdge = addPage({
      id: "security-steps",
      chapter: "security",
      runningEn: "Chapter II — How to Keep",
      runningJp: "Edge / Windows 対処手順",
      render: function () {
        const frag = document.createDocumentFragment();
        frag.appendChild(el("span", "p-kicker", "Step-by-Step"));
        frag.appendChild(el("h1", "p-h1", "Edge での保存手順"));

        const edgeFill = el("div", "plate-zone");
        edgeFill.appendChild(plate({
          src: "./public/edge_セキュリティ警告_手順1.png",
          w: 1698,
          h: 1020,
          cls: "is-compact",
          cap: "Edge 手順 1：右上ダウンロード欄の「...」から「保存」をクリック",
          caption: "**手順 1**：右上のダウンロード欄で `…` を押し **「保存」**（クリックで拡大）",
        }));
        edgeFill.appendChild(plate({
          src: "./public/edge_セキュリティ警告_手順2.png",
          w: 1698,
          h: 1020,
          cls: "is-compact",
          cap: "Edge 手順 2：「削除 ∨」の矢印から「保持する」をクリック",
          caption: "**手順 2**：青い「削除 ∨」の矢印を押し **「保持する」**",
        }));
        frag.appendChild(edgeFill);

        frag.appendChild(el("h2", "p-h2", "その他の画面が出た場合"));
        const tbl = el("table", "p-table is-stack-mobile");
        const tbody = el("tbody");
        const rows = [
          ["Windows SmartScreen", "初回起動の青い画面で **「詳細情報」→「実行」**（次回以降は出ません）"],
          ["Google Chrome", "[[Ctrl]] + [[J]] で履歴を開き **「保存 / 続行」** を選択"],
          ["ウイルス対策ソフト", "配布元 Releases のファイルであることを確認し、`Dread Hunger` フォルダを除外設定へ追加"],
        ];
        for (let i = 0; i < rows.length; i += 1) {
          const tr = el("tr");
          const td1 = el("td");
          td1.style.width = "34%";
          td1.appendChild(el("strong", "", rows[i][0]));
          const td2 = el("td");
          td2.appendChild(rich(rows[i][1]));
          tr.appendChild(td1);
          tr.appendChild(td2);
          tbody.appendChild(tr);
        }
        tbl.appendChild(tbody);
        frag.appendChild(tbl);
        return frag;
      },
    });
    tocEntries.push({ group: "II. 安全警告について", title: "Edge / Windows / Chrome の対処法", pageNo: pEdge });

    // p.13: Chapter III プライバシー方針 & ローカルファイル
    const pPrivacy = addPage({
      id: "privacy",
      chapter: "privacy",
      runningEn: "Chapter III — Privacy Policy",
      runningJp: "個人情報とローカルデータ",
      render: function () {
        const frag = document.createDocumentFragment();
        frag.appendChild(el("span", "p-kicker", "Chapter III"));
        frag.appendChild(el("h1", "p-h1", "個人情報の取得とデータの扱い"));

        const promise = el("div", "p-note is-ok");
        promise.appendChild(el("span", "p-note-title", "プライバシー情報は一切収集・送信しません"));
        promise.appendChild(rp("外部との通信は、ゲーム動作に必須の通信・GitHub（更新確認）・Cloudflare R2（MOD 取得）・画面フォントのみです。"));
        frag.appendChild(promise);

        frag.appendChild(el("h2", "p-h2", "一切収集しないもの"));
        frag.appendChild(rlist([
          "**アカウント・認証情報**：Steam / Epic のパスワード、メールアドレス、トークン等",
          "**利用統計・追跡**：起動回数・プレイ履歴・端末 ID などを開発者へ送る機能はありません",
          "**ボイス・チャットの保存**：独自音声は試合サーバーで中継するのみで、録音・外部保存しません",
          "**ゲーム外のファイル**：Dread Hunger フォルダと本ツールの設定・ログ以外は触れません",
        ]));

        frag.appendChild(el("h2", "p-h2", "PC 内に作られるファイル"));
        frag.appendChild(rp("レジストリは使いません。不要になったら `.exe` と以下を消すだけで元通りです。"));
        const tbl = el("table", "p-table is-stack-mobile");
        const tbody = el("tbody");
        const files = [
          ["`./launcher_config.json`", "ランチャーの設定（パス・ポート・ON/OFF）"],
          ["`Content\\Paks\\~dh_tool_mods\\`", "「MOD管理」の PAK 専用フォルダ（他 MOD に無影響）"],
          ["`./patch_runtime_*.log`", "サーバー動作ログ（直近 **3 試合分のみ自動保持**）"],
        ];
        for (let i = 0; i < files.length; i += 1) {
          const tr = el("tr");
          const td1 = el("td");
          td1.style.width = "48%";
          td1.appendChild(rich(files[i][0]));
          const td2 = el("td");
          td2.appendChild(rich(files[i][1]));
          tr.appendChild(td1);
          tr.appendChild(td2);
          tbody.appendChild(tr);
        }
        tbl.appendChild(tbody);
        frag.appendChild(tbl);
        return frag;
      },
    });
    tocEntries.push({ group: "III. 個人情報と通信", title: "プライバシー方針 ／ 通信先一覧", pageNo: pPrivacy });

    // p.14: すべての通信先一覧
    addPage({
      id: "network",
      chapter: "privacy",
      runningEn: "Chapter III — Network Ledger",
      runningJp: "発生するすべての通信先",
      render: function () {
        const frag = document.createDocumentFragment();
        frag.appendChild(el("span", "p-kicker", "Network Transparency"));
        frag.appendChild(el("h1", "p-h1", "発生するすべての通信先"));
        frag.appendChild(rp("実際のプログラムコード上で使用する通信先は、以下の 5 種類だけです。広告サーバーや謎の第三者サーバーへの通信はありません。", "p-lead"));

        const tbl = el("table", "p-table is-stack-mobile is-net-table");
        const thead = el("thead");
        const htr = el("tr");
        htr.appendChild(el("th", "", "通信先"));
        htr.appendChild(el("th", "", "ドメイン / 経路"));
        htr.appendChild(el("th", "", "用途"));
        thead.appendChild(htr);
        tbl.appendChild(thead);

        const tbody = el("tbody");
        const netRows = [
          ["**ゲーム本体・マルチ**", "Steam / EOS / 接続先サーバー（UDP `7895`・`7897` 等）", "起動・ログイン・部屋移動・試合同期など通常通信。独自音声も同じ UDP ポートを共有。"],
          ["**GitHub**（HTTPS）", "`api.github.com` / `github.com` / `*.githubusercontent.com`", "「更新確認」時のバージョン取得と、更新時の `.exe` 取得（SHA-256 検証）。"],
          ["**Cloudflare R2**（HTTPS）", "`dh.asashishi.jp`", "「MOD管理」のプレビュー画像と PAK MOD（`.pak`）取得（SHA-512 検証）。"],
          ["**Google Fonts**（HTTPS）", "`fonts.googleapis.com` / `fonts.gstatic.com`", "フォント読込のみ。オフラインでも PC 標準フォントで動作。"],
          ["**PC 内部のみ**（非公開）", "`127.0.0.1`（既定 TCP `7893`）", "サーバーランチャーとゲーム本体をつなぐ内部連絡用。外部へは一切出ません。"],
        ];
        for (let i = 0; i < netRows.length; i += 1) {
          const tr = el("tr");
          for (let j = 0; j < 3; j += 1) {
            const td = el("td");
            if (j === 0) td.style.width = "26%";
            if (j === 1) td.style.width = "32%";
            td.appendChild(rich(netRows[i][j]));
            tr.appendChild(td);
          }
          tbody.appendChild(tr);
        }
        tbl.appendChild(tbody);
        frag.appendChild(tbl);

        const note = el("div", "p-note page-bottom");
        note.appendChild(el("span", "p-note-title", "補足"));
        note.appendChild(rp("GitHub・Cloudflare R2・Google Fonts へアクセスする際は、通常の Web 閲覧と同じく通信に必要な最低限の情報（接続元 IP 等）が各インフラ側へ届きますが、作者が個人特定や追跡に使うことは一切ありません。"));
        frag.appendChild(note);
        return frag;
      },
    });

    // p.15: Chapter IV — 4.1 クライアント設定 & 4.4 連携サーバー MOD
    const pFeatures = addPage({
      id: "features",
      chapter: "features",
      runningEn: "Chapter IV — Arsenal & Options",
      runningJp: "クライアント設定・連携MOD",
      render: function () {
        const frag = document.createDocumentFragment();
        frag.appendChild(el("span", "p-kicker", "Chapter IV"));
        frag.appendChild(el("h1", "p-h1", "機能・MOD・新呪文 一覧"));

        if (!window.DH_WIKI_CATALOG) {
          const err = el("div", "p-note is-danger");
          err.appendChild(el("span", "p-note-title", "js/catalog.js の読み込みに失敗しました"));
          err.appendChild(rp("`js/catalog.js` が正しく配置されているか確認してください。"));
          frag.appendChild(err);
          return frag;
        }

        frag.appendChild(el("h2", "p-h2", "4.1 クライアントランチャー設定"));
        const cWrap = el("div", "entry-list");
        for (let i = 0; i < clientOptions.length; i += 1) {
          const it = clientOptions[i];
          cWrap.appendChild(buildEntry({
            title: it.title,
            tags: [{ label: it.defaultOn ? "既定 ON" : "既定 OFF", cls: it.defaultOn ? "is-on" : "" }],
            description: it.description,
          }));
        }
        frag.appendChild(cWrap);

        frag.appendChild(el("h2", "p-h2", "4.4 クライアント必須のサーバー MOD"));
        const lWrap = el("div", "entry-list");
        for (let i = 0; i < linked.length; i += 1) {
          const it = linked[i];
          lWrap.appendChild(buildEntry({
            num: it.num,
            title: it.title,
            tags: it.requirement ? [{ label: it.requirement, cls: "is-danger" }] : [],
            file: it.file,
            description: it.description,
          }));
        }
        frag.appendChild(lWrap);
        return frag;
      },
    });
    tocEntries.push({ group: "IV. 機能・MOD・新呪文一覧", title: "クライアント設定 ／ PAK MOD (" + pakMods.length + "種)", pageNo: pFeatures });

    // p.16: 4.2 クライアント PAK MOD
    addPage({
      id: "pak",
      chapter: "features",
      runningEn: "Chapter IV — Client PAKs",
      runningJp: "クライアント PAK MOD",
      render: function () {
        const frag = document.createDocumentFragment();
        frag.appendChild(el("span", "p-kicker", "Section 4.2"));
        frag.appendChild(el("h1", "p-h1", "クライアント PAK MOD（" + pakMods.length + "種）"));
        frag.appendChild(rp("「MOD管理」タブからワンクリック導入できます（SHA-512 検証・`.sig` 自動生成・`~dh_tool_mods\\` へ隔離配置）。画像クリックで拡大。", "p-lead"));

        const wrap = el("div", "entry-list");
        for (let i = 0; i < pakMods.length; i += 1) {
          const it = pakMods[i];
          const row = el("article", "pak-item");
          if (it.image) {
            const btn = el("button", "pak-thumb");
            btn.type = "button";
            btn.title = "クリックして拡大表示";
            btn.setAttribute("data-lb", it.image);
            btn.setAttribute("data-cap", it.title);
            const img = el("img");
            img.src = it.image;
            img.alt = it.title + " のプレビュー";
            img.decoding = "sync";
            img.addEventListener("error", function () {
              btn.style.display = "none";
              row.classList.add("no-thumb");
            });
            btn.appendChild(img);
            btn.appendChild(makeZoomBadge(true));
            row.appendChild(btn);
          } else {
            row.classList.add("no-thumb");
          }
          const body = el("div");
          const head = el("div", "entry-head");
          head.appendChild(el("h4", "entry-title", it.title));
          if (it.file) head.appendChild(el("span", "entry-file", it.file));
          body.appendChild(head);
          body.appendChild(rp(it.description));
          row.appendChild(body);
          wrap.appendChild(row);
        }
        frag.appendChild(wrap);
        return frag;
      },
    });

    // 4.3 新呪文（自動ページ分割）
    const spellChunks = chunk(spells, PAGE_LIMITS.spellsPerPage);
    let firstSpellPage = null;
    for (let ci = 0; ci < spellChunks.length; ci += 1) {
      const group = spellChunks[ci];
      const pgNo = addPage({
        id: ci === 0 ? "spells" : "spells-" + (ci + 1),
        chapter: "features",
        runningEn: "Chapter IV — Grimoire (" + (ci + 1) + "/" + spellChunks.length + ")",
        runningJp: "新呪文（カスタムスペル）",
        render: (function (slice, chunkIdx) {
          return function () {
            const frag = document.createDocumentFragment();
            frag.appendChild(el("span", "p-kicker", "Section 4.3 — Grimoire"));
            frag.appendChild(el("h1", "p-h1", chunkIdx === 0
              ? "新呪文 " + spells.length + " 種（" + (chunkIdx + 1) + "/" + spellChunks.length + "）"
              : "新呪文（続き・" + (chunkIdx + 1) + "/" + spellChunks.length + "）"));
            const isLastSpellPage = chunkIdx === spellChunks.length - 1;
            const hasEmptySpellSlot = isLastSpellPage && slice.length < PAGE_LIMITS.spellsPerPage;
            const wrapCls = hasEmptySpellSlot
              ? "entry-list is-spell-grid has-foot-slot"
              : isLastSpellPage
                ? "entry-list is-spell-grid is-spell-grid-full"
                : "entry-list is-spell-grid";
            const wrap = el("div", wrapCls);
            for (let k = 0; k < slice.length; k += 1) {
              const s = slice[k];
              const tags = [];
              if (s.badge) tags.push({ label: s.badge, cls: "is-accent" });
              if (s.cooldown) tags.push({ label: s.cooldown, cls: "" });
              wrap.appendChild(buildEntry({
                cls: "is-spell",
                title: s.title,
                tags: tags,
                file: s.file,
                description: s.description,
                tiers: s.tiers,
                note: s.note,
              }));
            }
            let spNote = null;
            if (isLastSpellPage) {
              spNote = el("div", hasEmptySpellSlot ? "p-note is-spell-foot" : "p-note is-spell-foot page-bottom");
              spNote.appendChild(el("span", "p-note-title", "使用時の前提"));
              spNote.appendChild(rp("試合前にサーバー側で **「カスタムスペル(新呪文" + spells.length + "種)」** を ON にし、参加者全員がクライアント **「MOD管理」** タブから `DH_TotemSpells_Client_p.pak` を導入したうえで、**ロビーの馬車**から装備してください（5 種ごとのページ送り・ロビー図鑑の解説動画に対応）。"));
              if (hasEmptySpellSlot) {
                wrap.appendChild(spNote);
              }
            }
            frag.appendChild(wrap);
            if (spNote && !hasEmptySpellSlot) {
              frag.appendChild(spNote);
            }
            return frag;
          };
        })(group, ci),
      });
      if (firstSpellPage === null) firstSpellPage = pgNo;
    }
    if (firstSpellPage !== null) {
      tocEntries.push({ group: "IV. 機能・MOD・新呪文一覧", title: "新呪文・カスタムスペル (" + spells.length + "種)", pageNo: firstSpellPage });
    }

    // 4.5 自動適用 JS パッチ
    const defChunks = chunk(defaults, PAGE_LIMITS.defaultsPerPage);
    let firstDefPage = null;
    for (let ci = 0; ci < defChunks.length; ci += 1) {
      const group = defChunks[ci];
      const pgNo = addPage({
        id: ci === 0 ? "default-js" : "default-js-" + (ci + 1),
        chapter: "features",
        runningEn: "Chapter IV — Built-in JS",
        runningJp: "自動適用 JS パッチ",
        render: (function (slice) {
          return function () {
            const frag = document.createDocumentFragment();
            frag.appendChild(el("span", "p-kicker", "Section 4.5"));
            frag.appendChild(el("h1", "p-h1", "自動適用 JS パッチ（" + defaults.length + "種）"));
            const wrap = el("div", "entry-list");
            for (let k = 0; k < slice.length; k += 1) {
              const d = slice[k];
              wrap.appendChild(buildEntry({
                title: d.title,
                tags: [{ label: "常時 ON", cls: "is-on" }],
                file: d.file,
                description: d.description,
              }));
            }
            frag.appendChild(wrap);
            frag.appendChild(rp("サーバー起動時に毎回自動で読み込まれます。チェック操作は不要です。", "p-page-foot page-bottom"));
            return frag;
          };
        })(group),
      });
      if (firstDefPage === null) firstDefPage = pgNo;
    }
    if (firstDefPage !== null) {
      tocEntries.push({ group: "IV. 機能・MOD・新呪文一覧", title: "自動適用 JS パッチ (" + defaults.length + "種)", pageNo: firstDefPage });
    }

    // 4.6 実用系 MOD
    const pracChunks = chunk(practical, PAGE_LIMITS.practicalPerPage);
    let firstPracPage = null;
    for (let ci = 0; ci < pracChunks.length; ci += 1) {
      const group = pracChunks[ci];
      const range = numRange(group);
      const pgNo = addPage({
        id: ci === 0 ? "practical" : "practical-" + (ci + 1),
        chapter: "features",
        runningEn: "Chapter IV — Practical MODs",
        runningJp: "実用系 MOD (" + range + ")",
        render: (function (slice, chunkIdx, rLabel) {
          return function () {
            const frag = document.createDocumentFragment();
            frag.appendChild(el("span", "p-kicker", "Section 4.6 — Server Only"));
            frag.appendChild(el("h1", "p-h1", "実用系 MOD（" + rLabel + "）"));
            const wrap = el("div", "entry-list");
            for (let k = 0; k < slice.length; k += 1) {
              const m = slice[k];
              wrap.appendChild(buildEntry({
                cls: "is-compact-mod",
                num: m.num,
                title: m.title,
                tags: m.conflict ? [{ label: m.conflict, cls: "is-danger" }] : [],
                file: m.file,
                description: m.description,
              }));
            }
            frag.appendChild(wrap);
            if (chunkIdx === 0) {
              frag.appendChild(rp("ホストが選ぶだけで動作します。参加者側の追加導入は不要です。", "p-page-foot page-bottom"));
            }
            return frag;
          };
        })(group, ci, range),
      });
      if (firstPracPage === null) firstPracPage = pgNo;
    }
    if (firstPracPage !== null) {
      tocEntries.push({ group: "IV. 機能・MOD・新呪文一覧", title: "実用系 MOD (" + numRange(practical) + ")", pageNo: firstPracPage });
    }

    // 4.7 バラエティ MOD
    const funChunks = chunk(fun, PAGE_LIMITS.funPerPage);
    let firstFunPage = null;
    for (let ci = 0; ci < funChunks.length; ci += 1) {
      const group = funChunks[ci];
      const range = numRange(group);
      const pgNo = addPage({
        id: ci === 0 ? "fun" : "fun-" + (ci + 1),
        chapter: "features",
        runningEn: "Chapter IV — Variant MODs",
        runningJp: "バラエティ MOD (" + range + ")",
        render: (function (slice, chunkIdx, rLabel) {
          return function () {
            const frag = document.createDocumentFragment();
            frag.appendChild(el("span", "p-kicker", "Section 4.7 — Server Only"));
            frag.appendChild(el("h1", "p-h1", "バラエティ MOD（" + rLabel + "）"));
            const wrap = el("div", "entry-list");
            for (let k = 0; k < slice.length; k += 1) {
              const m = slice[k];
              wrap.appendChild(buildEntry({
                cls: "is-compact-mod",
                num: m.num,
                title: m.title,
                tags: m.conflict ? [{ label: m.conflict, cls: "is-danger" }] : [],
                file: m.file,
                description: m.description,
              }));
            }
            frag.appendChild(wrap);
            if (chunkIdx === 0) {
              frag.appendChild(rp("お祭り・練習・クルージング観賞用のユニークなルールです（参加者導入不要）。", "p-page-foot page-bottom"));
            }
            return frag;
          };
        })(group, ci, range),
      });
      if (firstFunPage === null) firstFunPage = pgNo;
    }
    if (firstFunPage !== null) {
      tocEntries.push({ group: "IV. 機能・MOD・新呪文一覧", title: "バラエティ・特殊 MOD (" + numRange(fun) + ")", pageNo: firstFunPage });
    }

    // 4.8a サーバーランチャー管理機能
    const pAdmin = addPage({
      id: "admin",
      chapter: "features",
      runningEn: "Chapter IV — Server Control",
      runningJp: "サーバー管理機能",
      render: function () {
        const frag = document.createDocumentFragment();
        frag.appendChild(el("span", "p-kicker", "Section 4.8 — Server"));
        frag.appendChild(el("h1", "p-h1", "サーバー管理機能"));
        const wrap = el("div");
        for (let i = 0; i < admins.length; i += 1) {
          const a = admins[i];
          wrap.appendChild(buildEntry({
            title: a.title,
            tags: a.badge ? [{ label: a.badge, cls: "is-accent" }] : [],
            description: a.description,
          }));
        }
        frag.appendChild(wrap);

        frag.appendChild(el("h2", "p-h2", "調整できる主な試合ルール"));
        const tbl = el("table", "p-table is-stack-mobile");
        const tbody = el("tbody");
        const specs = [
          ["最大人数 ／ 傀儡人数", "`1〜8` 人 ／ `0〜8` 人（既定 `8` / `2`）"],
          ["暴風雪前日数 ／ 1 日の長さ", "`2〜7` 日 ／ `5〜16` 分（既定 `3` / `9`）"],
          ["動物ダメージ・寒さ・空腹", "`0.25〜3.0` 倍（既定 `1.0`）"],
          ["石炭の燃焼速度", "`0.1〜2.0` 倍（既定 `1.0`）"],
          ["ゲーム UDP ポート", "既定 `7895` / `7897`（交互切替・固定を選択可）"],
        ];
        for (let i = 0; i < specs.length; i += 1) {
          const tr = el("tr");
          const td1 = el("td");
          td1.style.width = "46%";
          td1.appendChild(el("strong", "", specs[i][0]));
          const td2 = el("td");
          td2.appendChild(rich(specs[i][1]));
          tr.appendChild(td1);
          tr.appendChild(td2);
          tbody.appendChild(tr);
        }
        tbl.appendChild(tbody);
        frag.appendChild(tbl);
        return frag;
      },
    });
    tocEntries.push({ group: "IV. 機能・MOD・新呪文一覧", title: "サーバー管理 ／ F10 コマンド早見", pageNo: pAdmin });

    // 4.8b クライアント F10 コマンド早見
    addPage({
      id: "console",
      chapter: "features",
      runningEn: "Chapter IV — Console Commands",
      runningJp: "F10 コマンド早見",
      render: function () {
        const frag = document.createDocumentFragment();
        frag.appendChild(el("span", "p-kicker", "Section 4.8 — Client"));
        frag.appendChild(el("h1", "p-h1", "F10 コマンド早見表"));
        frag.appendChild(rp("ゲーム内で [[F10]]（推奨）または [[~]] を押して入力します。ボタンをクリックするとコピーできます。", "p-lead"));

        const tbl = el("table", "p-table is-stack-mobile is-cmd-table");
        const thead = el("thead");
        const htr = el("tr");
        htr.appendChild(el("th", "", "コマンド"));
        htr.appendChild(el("th", "", "効果"));
        thead.appendChild(htr);
        tbl.appendChild(thead);

        const tbody = el("tbody");
        for (let i = 0; i < commands.length; i += 1) {
          const c = commands[i];
          const tr = el("tr");
          const td1 = el("td");
          td1.style.width = "45%";
          td1.appendChild(copyBtn(c.label, c.copy));
          const td2 = el("td");
          td2.appendChild(rich(c.effect));
          tr.appendChild(td1);
          tr.appendChild(td2);
          tbody.appendChild(tr);
        }
        tbl.appendChild(tbody);
        frag.appendChild(tbl);

        const pMore = el("p", "p-lead");
        pMore.style.marginTop = "clamp(14px, 2vh, 24px)";
        pMore.appendChild(rich("召喚（`Summon`）全表などの完全版は "));
        pMore.appendChild(extLink(commandsUrl, "GitHub の COMMANDS.md ↗"));
        pMore.appendChild(document.createTextNode(" をご覧ください。"));
        frag.appendChild(pMore);
        return frag;
      },
    });

    // 奥付が必ず右ページ（偶数ページ）に来るよう調整
    if (list.length % 2 === 0) {
      addPage({
        id: "notes",
        chapter: "colophon",
        runningEn: "Field Notes",
        runningJp: "航海余白",
        render: function () {
          return el("div", "lined-memo", "— Finis —");
        },
      });
    }

    // 最終右ページ: 奥付
    addPage({
      id: "colophon",
      chapter: "colophon",
      runningEn: "Colophon",
      runningJp: "奥付・ライセンス",
      render: function () {
        const box = el("div", "colophon");
        const ns = "http://www.w3.org/2000/svg";
        const svg = document.createElementNS(ns, "svg");
        svg.setAttribute("viewBox", "0 0 24 24");
        svg.setAttribute("fill", "none");
        svg.setAttribute("stroke", "currentColor");
        svg.setAttribute("stroke-width", "1.6");
        svg.setAttribute("stroke-linecap", "round");
        const circle = document.createElementNS(ns, "circle");
        circle.setAttribute("cx", "12");
        circle.setAttribute("cy", "5");
        circle.setAttribute("r", "2.2");
        const path = document.createElementNS(ns, "path");
        path.setAttribute("d", "M12 7.2V21M8 11h8M5 14c0 4.2 3.1 7 7 7s7-2.8 7-7");
        svg.appendChild(circle);
        svg.appendChild(path);
        box.appendChild(svg);

        box.appendChild(el("p", "colophon-title", "DH_Tool_JA"));
        box.appendChild(el("div", "colophon-ver", "Handbook — " + version));
        box.appendChild(rp("作者：**アサネオン** / Build With Antigravity"));

        const collab = el("p");
        collab.style.fontSize = "0.84rem";
        collab.appendChild(document.createTextNode("オリジナル品の協力者："));
        collab.appendChild(extLink("https://x.com/0achad0", "ひなもん", "colophon-nowrap"));
        collab.appendChild(document.createTextNode(" ・ "));
        collab.appendChild(el("span", "colophon-nowrap", "とまとざうるす"));
        box.appendChild(collab);

        box.appendChild(el("div", "colophon-rule"));

        const noteHeading = el("p", "colophon-note colophon-note-heading", "注記：");
        box.appendChild(noteHeading);

        const note1 = el("p", "colophon-note");
        note1.textContent =
          "本ソフトウェアのパッケージ内には本ライセンス（DH_Tool_JA Custom Source-Available Non-Commercial License）が含まれています。ソフトウェア本体のみを配布する場合、本ライセンスを別途配布する必要はありません。ダウンロードした時点で、本ライセンスの内容を承知し同意したものとみなされます。";
        box.appendChild(note1);

        const note2 = el("p", "colophon-note");
        note2.textContent =
          "本アプリはすべてがオリジナルではなく、「狂人モード」など、プレイヤーコミュニティによって作成された公開ファイルの一部を使用しています。ライセンスに記載の通り、本アプリではこれらに一部の改変および統合を行っています。権利者の方が必要と判断された場合は、クレジット表記または削除に対応いたしますので、本プロジェクトのメンテナーまでご連絡ください。";
        box.appendChild(note2);

        const rights = el("p", "colophon-rights", "Dread Hunger およびカバー画像の権利は各権利者に帰属します。");
        box.appendChild(rights);

        const backBtn = el("button", "colophon-btn", "本を閉じる（表紙へ）");
        backBtn.type = "button";
        backBtn.setAttribute("data-goto-page", "0");
        box.appendChild(backBtn);
        return box;
      },
    });

    const chapterAnchors = [
      { key: "cover", label: "表紙", pageNo: 0 },
      { key: "toc", label: "目次", pageNo: 1 },
      { key: "usage", label: "I. 使い方", pageNo: pUsage },
      { key: "security", label: "II. 安全警告", pageNo: pSecurity },
      { key: "privacy", label: "III. 個人情報", pageNo: pPrivacy },
      { key: "features", label: "IV. 機能・MOD", pageNo: pFeatures },
    ];

    const tabFrag = document.createDocumentFragment();
    for (let i = 0; i < chapterAnchors.length; i += 1) {
      const ch = chapterAnchors[i];
      const b = el("button", "chap-tab", ch.label);
      b.type = "button";
      b.setAttribute("data-chap-key", ch.key);
      b.setAttribute("data-goto-page", String(ch.pageNo));
      tabFrag.appendChild(b);
    }
    chapterTabsEl.replaceChildren(tabFrag);
    return { pages: list, chapterAnchors: chapterAnchors };
  }

  /**
   * 閉じた単冊ハードカバー表紙 DOM を生成する。
   * @returns {HTMLElement} 表紙要素
   */
  function makeClosedCover(pageCount) {
    const version = (window.DH_WIKI_CATALOG && window.DH_WIKI_CATALOG.meta && window.DH_WIKI_CATALOG.meta.version) || "v2.2.0";
    const div = el("div", "page-cover-closed");

    const art = el("img", "cover-closed-art");
    art.src = LINKS.heroArt;
    art.alt = "極海に停泊する Dread Hunger の探検艦";
    art.decoding = "sync";
    art.addEventListener("error", function () { art.style.display = "none"; });
    div.appendChild(art);

    // 背表紙から前表紙の装訂継ぎ目を途切れなく覆う革装ラップ（外周ベベル含む）
    const wrap = el("div", "cover-leather-wrap");
    wrap.setAttribute("aria-hidden", "true");
    div.appendChild(wrap);

    div.appendChild(el("div", "cover-emboss-frame"));

    const topRow = el("div", "cover-top-row");
    topRow.appendChild(el("span", "", "Arctic Expedition Companion"));
    topRow.appendChild(el("span", "", version));
    div.appendChild(topRow);

    const bottom = el("div", "cover-bottom-block");
    const logo = el("img", "cover-logo");
    logo.src = LINKS.logo;
    logo.alt = "DREAD HUNGER";
    logo.width = 640;
    logo.height = 360;
    logo.decoding = "sync";
    const fb = el("div", "cover-logo-fallback", "DREAD HUNGER");
    logo.addEventListener("error", function () {
      logo.style.display = "none";
      fb.style.display = "block";
    });
    bottom.appendChild(logo);
    bottom.appendChild(fb);

    bottom.appendChild(el("h1", "cover-h1", "DH_Tool_JA ガイド Wiki"));
    bottom.appendChild(el("p", "cover-lead", "DreadHunger（ドレハン）サ終後も個人サーバーで仲間と遊べる、非商用・ソース公開の日本語ランチャー＆新サボ・MOD ツールです。"));

    const acts = el("div", "cover-actions");
    acts.appendChild(extLink(LINKS.releases, "GitHub Releases", "cover-btn-ghost"));
    const openBtn = el("button", "cover-btn-primary", "本を開く");
    openBtn.type = "button";
    openBtn.setAttribute("data-goto-page", "1");
    acts.appendChild(openBtn);
    bottom.appendChild(acts);

    div.appendChild(bottom);

    const meta = el("div", "cover-meta");
    meta.appendChild(el("span", "cover-meta-seg", "Windows 64-bit (Steam版)"));
    meta.appendChild(el("span", "cover-meta-sep", " ・ "));
    meta.appendChild(el("span", "cover-meta-seg", "全 " + pageCount + " ページ"));
    meta.appendChild(el("span", "cover-meta-sep is-hide-sm", " ・ "));
    meta.appendChild(el("span", "cover-meta-seg is-hint", "「本を開く」または → キーで開く"));
    div.appendChild(meta);
    return div;
  }

  /**
   * 指定ページ番号 (1..N) の羊皮紙ページ DOM を生成する。
   * @param {number} pageNo 1 始まりのページ番号
   * @param {"left"|"right"} side 左右の配置
   * @returns {HTMLElement} ページ要素
   */
  function makeInteriorPage(pages, pageNo, side, isSingleMode) {
    const def = pages[pageNo - 1];
    const sec = el("section", "page " + (side === "left" ? "page-left" : "page-right"));
    applyParchmentVariation(sec, pageNo, side);
    if (!def) return sec;
    sec.setAttribute("aria-label", "ページ " + pageNo + " " + def.runningJp);

    const run = el("div", "page-running");
    if (side === "left") {
      run.appendChild(el("span", "run-en", def.runningEn));
      run.appendChild(el("span", "", def.runningJp));
    } else {
      run.appendChild(el("span", "", def.runningJp));
      run.appendChild(el("span", "run-en", def.runningEn));
    }
    sec.appendChild(run);

    const body = el("div", "page-scroll");
    body.appendChild(def.render());
    sec.appendChild(body);

    const folio = el("div", "page-folio");
    if (side === "left" || isSingleMode) {
      const prevCorner = el("button", "folio-corner-btn is-left", "‹ 前へ");
      prevCorner.type = "button";
      prevCorner.setAttribute("data-turn", "prev");
      folio.appendChild(prevCorner);
    }
    folio.appendChild(el("span", "", "— " + pad2(pageNo) + " —"));
    if ((side === "right" || isSingleMode) && pageNo < pages.length) {
      const nextCorner = el("button", "folio-corner-btn is-right", "次へ ›");
      nextCorner.type = "button";
      nextCorner.setAttribute("data-turn", "next");
      folio.appendChild(nextCorner);
    }
    sec.appendChild(folio);
    return sec;
  }

  /* ===================================================================
     3. モジュール公開
     =================================================================== */

  NS.pages = Object.freeze({
    buildBook: buildBook,
    makeClosedCover: makeClosedCover,
    makeInteriorPage: makeInteriorPage,
  });
})(typeof globalThis !== "undefined" ? globalThis : window);
