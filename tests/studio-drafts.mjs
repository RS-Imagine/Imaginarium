// Run after npm run build with node --test tests/studio-drafts.mjs.
// Use Wrangler's local runtime with ephemeral R2 and no external services.
import assert from "node:assert/strict";
import { randomBytes, randomUUID } from "node:crypto";
import { resolve } from "node:path";
import { test } from "node:test";
import { Miniflare, convertV4MiniflareOptions } from "miniflare";

test("Studio draft lifecycle", async (t) => {
  const username = "writer";
  const password = randomBytes(24).toString("hex");
  const mf = new Miniflare(convertV4MiniflareOptions({
    host: "127.0.0.1", port: 0, cf: false, compatibilityDate: "2026-12-08",
    modulesRoot: resolve("build"),
    modules: [
      { type: "ESModule", path: resolve("build/index.js") },
      { type: "CompiledWasm", path: resolve("build/index_bg.wasm") },
    ],
    r2Buckets: ["STUDIO_BUCKET"], r2Persist: false,
    bindings: {
      IMAGINARIUM_STUDIO_USERNAME: username,
      IMAGINARIUM_STUDIO_PASSWORD: password,
      STUDIO_VERSION_METADATA: { id: randomUUID() },
    },
    outboundService: () => new Response(null, { status: 403 }),
  }));
  t.after(() => mf.dispose());
  const bucket = await mf.getR2Bucket("STUDIO_BUCKET");
  const origin = "https://studio.example.test";
  let cookie = "";
  async function request(path, fields, status = fields ? 303 : 200) {
    const response = await mf.dispatchFetch(origin + path, {
      method: fields ? "POST" : "GET", headers: { origin, cookie },
      body: fields && new URLSearchParams(fields), redirect: "manual",
    });
    const text = await response.text();
    assert.equal(response.status, status, path + " returned " + response.status);
    if (path === "/studio/login") cookie = response.headers.get("set-cookie").split(";")[0];
    return text;
  }

  async function multipart(path, data, status = 200) {
    const post = new Request(origin, {method: "POST", body: data});
    const response = await mf.dispatchFetch(origin + path, {
      method: "POST", headers: {origin, cookie, "content-type": post.headers.get("content-type")},
      body: await post.arrayBuffer(), redirect: "manual",
    });
    const text = await response.text();
    assert.equal(response.status, status, `${path}: ${text.slice(-250)}`);
    return text;
  }

  // The sign-in page can use the shared Studio stylesheet before authentication.
  const cssURL = origin + "/studio/theme.css";
  const css = await mf.dispatchFetch(cssURL);
  assert.equal(css.status, 200);
  assert.match(css.headers.get("content-type"), /text\/css/);
  const etag = css.headers.get("etag");
  assert.ok(etag);
  const sheet = await css.text();
  assert.ok(sheet.includes(".studio-login") && sheet.includes("--accent-fill:"));
  assert.ok(!sheet.includes(".article-archive-link h3"));
  const notModified = await mf.dispatchFetch(cssURL, {headers: {"If-None-Match": etag}});
  assert.equal(notModified.status, 304);
  assert.equal(await notModified.text(), "");
  const head = await mf.dispatchFetch(cssURL, {method: "HEAD"});
  assert.equal(head.status, 200);
  assert.equal(head.headers.get("etag"), etag);
  assert.equal(await head.text(), "");

  const markdownModule = origin + "/studio/live/markdown_bg.wasm";
  const beforeLogin = await mf.dispatchFetch(markdownModule, {redirect: "manual"});
  assert.equal(beforeLogin.status, 303);
  assert.equal(beforeLogin.headers.get("location"), "/studio/login");
  await request("/studio/login", { username, password });
  const boot = await request("/studio/live/start.js");
  assert.match(boot, /import\('\.\/markdown\.js\?v=[a-f0-9]{64}'\)/);
  for (const path of ["/studio/live/preview_bg.wasm", "/studio/live/markdown_bg.wasm"]) {
    const asset = await mf.dispatchFetch(origin + path, {headers: {cookie}});
    assert.equal(asset.status, 200);
    assert.equal(asset.headers.get("content-type"), "application/wasm");
    assert.match(asset.headers.get("cache-control"), /private.*must-revalidate/);
    assert.deepEqual(Array.from(new Uint8Array(await asset.arrayBuffer()).slice(0, 4)), [0, 97, 115, 109]);
  }
  const csrf = (await request("/studio")).match(/name="csrf"[^>]*value="([a-f0-9]{64})"/)[1];
  await request("/studio/settings", {
    csrf, revision: 0, title: "山海集", headline: "测试", reading_font: "sans",
    subtitle: "", description: "", footer: "", default_author: "", about: "",
  });
  assert.match(await request("/studio"), /<title>山海集 Studio<\/title>/);

  for (const kind of ["articles", "shorts"]) {
    const article = kind === "articles";
    const id = randomBytes(16).toString("hex");
    const base = `/studio/${kind}/${id}`;
    const edit = base + "/edit";
    const fields = { csrf, markdown: "正文" };
    if (article) Object.assign(fields, { title: "文章", slug: "demo", date: "2026/10/23" });
    await request(`/studio/${kind}/new`, { ...fields, draft_id: id });
    assert.match(await request(edit), /name="delete"/);
    const list = await request(article ? "/studio" : "/studio/shorts");
    assert.match(list, article ? /placeholder="搜索标题、摘要或地址"/ : /placeholder="搜索正文、作者或时间"/);
    if (article) {
      assert.match(list, /class="studio-overview"/);
      assert.match(list, /class="studio-month"/);
      assert.match(list, /datetime="2026-10-23" class="has-entry"/);
      assert.doesNotMatch(await request("/studio?filter=draft"), /class="studio-overview"/);
      assert.match(await request(edit), /placeholder="yyyy\/mm\/dd"/);
      const header = await bucket.get("studio/v1/drafts/articles/" + id);
      assert.equal((await header.json()).date, "2026-10-23");
    }

    const remove = { csrf, revision: 1, markdown: "", delete: 0 };
    await request(edit, { ...remove, csrf: "bad" }, 403);
    await request(edit, { ...remove, publish: 0 }, 403);
    await request(edit, { ...fields, revision: 1 });
    await request(edit, remove, 409);
    await request(edit, { ...fields, revision: 2, publish: 0 });
    assert.doesNotMatch(await request(edit), /name="delete"/);
    if (article) {
      const home = await request("/");
      assert.match(home, /class="primary-nav reader-glass-nav reader-dock"[^>]*data-items="3"/);
      assert.match(home, /class="dock-more"[^>]*popovertarget="dock-actions"/);
      assert.match(home, /id="dock-actions"[^>]*popover="auto".*?href="\/about\/".*?href="\/archive\/"/s);
      assert.match(home, /class="nook-frame nook-text"/);
      assert.match(await request("/archive/"), /class="article-archive-link"[^>]*href="\/articles\/demo\/"/);
    }
    await request(edit, { ...remove, revision: 3, delete: 1 }, 409);
    await request(base + "/publication", { csrf, generation: 1, action: "withdraw" });
    await request(edit, { ...remove, revision: 3 }, 409);
    await request(edit, { ...remove, revision: 3, delete: 2 });
    await request(edit, undefined, 404);
    const bodies = await bucket.list({ prefix: `studio/v1/bodies/${kind}/${id}/` });
    assert.equal(bodies.objects.length, 0);
  }
  assert.equal((await bucket.list({ prefix: "studio/v1/control/draft/" })).objects.length, 0);

  await t.test("gallery preserves originals and prevents removing current references", async () => {
    const paths = [];
    for (let i = 0; i < 13; i++) {
      const data = new FormData();
      data.set("csrf", csrf);
      data.set("pick", "editor");
      const svg = '<svg xmlns="http://www.w3.org/2000/svg" width="20000" height="100">' +
        (i ? "" : " ".repeat(11 * 1024 * 1024)) + "</svg>";
      data.set("image", new File([svg], "art.svg", {type: "image/svg+xml"}));
      const path = await multipart("/studio/media", data);
      paths.push(path);
      if (!i) {
        const original = await mf.dispatchFetch(origin + path, {headers: {cookie}});
        assert.equal(original.headers.get("cache-control"), "no-store");
        assert.equal(original.headers.get("content-type"), "image/svg+xml");
        assert.match(original.headers.get("content-security-policy"), /sandbox/);
        assert.ok(await original.text() === svg);
      }
    }
    const target = paths[12];
    const galleryPath = "/studio/media?q=" + target.split("/").pop();
    const free = await request(galleryPath);
    assert.match(free, /data-usage="free"/);
    const form = free.match(/<form class="studio-media-delete".*?<\/form>/s)[0];
    const version = form.match(/name="version"[^>]*value="([^"]+)"/)[1];
    const deletion = {csrf, path: target, action: "delete", version};

    const id = randomBytes(16).toString("hex");
    const fields = {
      csrf, title: "图库", slug: "gallery", summary: "测试", date: "2026/06/12",
      author_names: "画家", markdown: paths.map(path => `![画](${path})`).join("\n\n"),
    };
    await request("/studio/articles/new", {...fields, draft_id: id});
    const edit = `/studio/articles/${id}/edit`;
    await request(edit, {...fields, revision: 1, publish: 0});
    const page = await request("/articles/gallery/");
    for (const path of paths) assert.ok(page.includes(path.replace("/studio/", "/articles/gallery/")));
    const publicPath = paths[12].replace("/studio/", "/articles/gallery/");
    const published = await mf.dispatchFetch(origin + publicPath);
    assert.equal(published.status, 200);
    assert.equal(published.headers.get("content-type"), "image/svg+xml");
    await published.arrayBuffer();
    assert.match(published.headers.get("cache-control"), /private, max-age=60/);
    const headers = {"If-None-Match": published.headers.get("etag")};
    assert.equal((await mf.dispatchFetch(origin + publicPath, {headers})).status, 304);
    const nextId = randomBytes(16).toString("hex");
    const otherFields = {csrf, title: "另一篇文章", markdown: `[原图](${target})`};
    await request("/studio/articles/new", {...otherFields, draft_id: nextId});
    const otherEdit = `/studio/articles/${nextId}/edit`;
    await request(edit, {...fields, title: "图库待发布", revision: 2});

    const gallery = await request(galleryPath);
    assert.match(gallery, /使用中 · 3 处/);
    assert.ok(gallery.includes(`href="${edit}">图库</a>`));
    assert.ok(gallery.includes(`href="${edit}">图库待发布</a>`));
    assert.ok(gallery.includes(`href="${otherEdit}">另一篇文章</a>`));
    assert.match(gallery, />图库<\/a><small[^>]*>已发布/);
    assert.match(gallery, />图库待发布<\/a><small[^>]*>草稿/);
    assert.match(gallery, /disabled[^>]*aria-label="图片正在使用，不能删除"/);
    assert.doesNotMatch(gallery, /class="studio-media-delete"/);
    // A tab opened before publication may still offer its old confirmation.
    assert.match(await request("/studio/media", deletion, 422), /仍被引用/);
    await request(target);
    assert.equal((await mf.dispatchFetch(origin + publicPath, {headers})).status, 304);

    await request(edit, {...fields, revision: 3, markdown: "无图片"});
    await request(otherEdit, {...otherFields, revision: 1, markdown: "无链接"});
    assert.match(await request(galleryPath), /使用中 · 1 处/);
    await request("/studio/media", deletion, 422); // Published copy remains.
    const shortId = randomBytes(16).toString("hex");
    const short = {csrf, draft_id: shortId, markdown: `![图](${target})`};
    await request("/studio/shorts/new", short);
    await request(`/studio/articles/${id}/publication`, {csrf, generation: 1, action: "withdraw"});
    assert.match(await request(galleryPath), /短记 · 草稿 × 1/);
    await request("/studio/media", deletion, 422);

    const settings = {csrf, title: "山海集", headline: "测试", reading_font: "sans",
      subtitle: "", description: "", footer: "", default_author: ""};
    await request("/studio/settings", {...settings, revision: 1, about: `[原图](${target})`});
    await request(`/studio/shorts/${shortId}/edit`, {csrf, revision: 1, markdown: "无图片", delete: 0});
    assert.match(await request(galleryPath), /关于 · 草稿 × 1/);
    await request("/studio/media", deletion, 422);
    await request("/studio/settings", {...settings, revision: 2, about: ""});

    // A damaged index must never be treated as an empty reference graph.
    const damaged = "studio/v1/drafts/articles/not-a-draft";
    await bucket.put(damaged, "{}");
    assert.match(await request(galleryPath), /暂时无法核实引用/);
    await request("/studio/media", deletion, 503);
    await request(target);
    await bucket.delete(damaged);
    assert.match(await request(galleryPath), /data-usage="free"/);
    await request("/studio/media", deletion);
    await request(target, undefined, 404);
    assert.equal((await mf.dispatchFetch(origin + publicPath, {headers})).status, 404);
    assert.equal((await bucket.list({prefix: "studio/v1/control/media/"})).objects.length, 0);
  });

  await t.test("gallery protects a shared avatar and both site icon versions", async () => {
    const png = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGNgAAAAAgABSK+kcQAAAABJRU5ErkJggg==", "base64");
    const data = new FormData();
    data.set("csrf", csrf);
    data.set("pick", "avatar");
    data.set("image", new File([png], "avatar.png", {type: "image/png"}));
    const path = await multipart("/studio/media", data);
    const gallery = "/studio/media?q=" + path.split("/").pop();
    const version = (await request(gallery)).match(/name="version"[^>]*value="([^"]+)"/)[1];
    const deletion = {csrf, path, action: "delete", version};

    const name = "图库验证员";
    await request("/studio/authors", {csrf, action: "add", name});
    const authorVersion = async () => {
      const list = await request("/studio/authors");
      const record = list.match(/<form [^>]*>[^<]*<input[^>]*name="csrf".*?<\/form>/gs)
        .find(row => row.includes(`name="name" value="${name}"`) && row.includes('name="version"'));
      return record.match(/name="version"[^>]*value="([^"]+)"/)[1];
    };
    await request("/studio/authors", {csrf, action: "save", name, image_url: path, version: await authorVersion()});
    assert.match(await request(gallery), /作者头像 × 1/);
    await request("/studio/media", deletion, 422);

    const icon = new FormData();
    icon.set("csrf", csrf);
    icon.set("revision", "3");
    icon.set("source", path);
    await multipart("/studio/settings/icon", icon, 303);
    await request("/studio/settings/publish", {csrf, revision: 4, public_revision: 0});
    await request("/studio/authors", {csrf, action: "save", name, image_url: "", version: await authorVersion()});
    assert.match(await request(gallery), /网站图标 · 草稿 × 1/);
    assert.match(await request(gallery), /网站图标 · 已发布 × 1/);
    await request("/studio/settings/icon/reset", {csrf, revision: 4});
    await request("/studio/media", deletion, 422);
    await request("/studio/settings/publish", {csrf, revision: 5, public_revision: 4});
    await request("/studio/media", deletion);
    await request(path, undefined, 404);
  });

  await t.test("publication dates precede draft key order across pages", async () => {
    for (let i = 1; i <= 21; i++) {
      const day = String(i).padStart(2, "0");
      const id = String(i).padStart(32, "0");
      const fields = {csrf, title: "排序" + day, slug: "order-" + day,
        summary: "排序", date: "2026/07/" + day, markdown: "正文"};
      await request("/studio/articles/new", {...fields, draft_id: id});
      await request("/studio/articles/" + id + "/edit", {...fields, revision: 1, publish: 0});
    }
    for (const path of ["/studio", "/", "/articles/", "/archive/"]) {
      const page = await request(path);
      assert.ok(page.includes("排序21") && page.indexOf("排序21") < page.indexOf("排序20"), path);
    }
    const next = (await request("/studio")).match(/href="(\/studio\?cursor=[^"]+)"/)[1];
    const rest = await request(next);
    assert.match(rest, /排序01/);
    assert.doesNotMatch(rest, /排序02/);
  });

  await t.test("home previews and short batches have independent sizes", async () => {
    for (let i = 0; i < 11; i++) {
      const id = randomBytes(16).toString("hex");
      const fields = {csrf, markdown: "短记" + i, date: "2026-09-08 10:" + String(i).padStart(2, "0")};
      await request("/studio/shorts/new", {...fields, draft_id: id});
      await request("/studio/shorts/" + id + "/edit", {...fields, revision: 1, publish: 0});
    }
    const count = html => html.match(/class="note-card/g)?.length ?? 0;
    assert.equal(count(await request("/")), 3);
    const first = await request("/shorts/");
    assert.equal(count(first), 10);
    const second = await request(first.match(/data-next="([^"]+)"/)[1]);
    assert.equal(count(second), 1);
    assert.doesNotMatch(second, /data-next=/);
  });

  await t.test("avatar URLs follow the public author and rotate with the profile", async () => {
    const author_names = "Qiuliner-Muse";
    const keys = [];
    for (const kind of ["articles", "shorts"]) {
      const id = randomBytes(16).toString("hex");
      const fields = {csrf, author_names, markdown: "同一作者"};
      if (kind === "articles") Object.assign(fields, {slug: "face", title: "署名", date: "2026/12/18"});
      await request("/studio/" + kind + "/new", {...fields, draft_id: id});
      const path = "/studio/" + kind + "/" + id;
      await request(path + "/edit", {...fields, revision: 1, publish: 0});
      keys.push(path);
    }
    const face = async path => (await request(path)).match(/src="(\/published\/avatars\/[a-f0-9]{32}\/[^"]+)"/)[1];
    const first = await face("/articles/face/");
    assert.equal(first, await face("/shorts/"));
    await request("/studio/authors", {csrf, action: "add", name: author_names});
    const current = await face("/articles/face/");
    assert.notEqual(current, first);
    assert.equal(current, await face("/shorts/"));
    const img = await mf.dispatchFetch(origin + current);
    assert.equal(img.status, 200);
    assert.match(img.headers.get("cache-control"), /private, max-age=3600, immutable/);
    const headers = {"If-None-Match": img.headers.get("etag")};
    await img.arrayBuffer();
    assert.equal((await mf.dispatchFetch(origin + current, {headers})).status, 304);
    for (const path of keys) {
      await request(path + "/publication", {csrf, generation: 1, action: "withdraw"});
    }
    assert.equal((await mf.dispatchFetch(origin + current, {headers})).status, 404);
  });
});
