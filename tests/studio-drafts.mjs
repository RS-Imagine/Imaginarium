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

  await t.test("gallery preserves originals and allows deleting published references", async () => {
    const paths = [];
    for (let i = 0; i < 13; i++) {
      const data = new FormData();
      data.set("csrf", csrf);
      data.set("pick", "editor");
      const svg = '<svg xmlns="http://www.w3.org/2000/svg" width="20000" height="100">' +
        (i ? "" : " ".repeat(11 * 1024 * 1024)) + "</svg>";
      data.set("image", new File([svg], "art.svg", {type: "image/svg+xml"}));
      const post = new Request(origin, {method: "POST", body: data});
      const upload = await mf.dispatchFetch(origin + "/studio/media", {
        method: "POST", headers: {origin, cookie, "content-type": post.headers.get("content-type")},
        body: await post.arrayBuffer(), redirect: "manual",
      });
      const path = await upload.text();
      assert.equal(upload.status, 200, path.slice(-250));
      paths.push(path);
      if (!i) {
        const original = await mf.dispatchFetch(origin + path, {headers: {cookie}});
        assert.equal(original.headers.get("content-type"), "image/svg+xml");
        assert.match(original.headers.get("content-security-policy"), /sandbox/);
        assert.ok(await original.text() === svg);
      }
    }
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
    const gallery = await request("/studio/media");
    assert.doesNotMatch(gallery, /只能删除未引用|暂停删除/);
    const form = gallery.match(/<form class="studio-media-delete".*?<\/form>/gs)
      .find(row => row.includes(paths[12]));
    const version = form.match(/name="version"[^>]*value="([^"]+)"/)[1];
    await request("/studio/media", {csrf, path: paths[12], action: "delete", version});
    await request(paths[12], undefined, 404);
    await request(publicPath, undefined, 404);
    await request(edit, {...fields, revision: 2});
  });
});
