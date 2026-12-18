# 原生备份与离线恢复

在 Studio → 设置 → 备份与安全中点「准备私有备份」。从准备到下载完毕暂停所有编辑。小站下载一个 ZIP（清单 v1），分卷时逐一下载**同一组的全部 ZIP**（清单 v2），不要拼接文件。内容有变动就整组重下；单卷中断且内容未变，可以重新下载该卷。HTTP 200 只表示开始下载。

- ZIP **未加密**。包含草稿、当前公开快照、撤回状态、地址与别名、网站设置和图标、署名与头像、原图和必要的旧版隐藏标记，不包含登录凭据、会话、并发操作保护记录、日志或失效历史快照。请在加密磁盘上操作，保留原始 ZIP 和可信渠道记录的文件摘要；内部 SHA-256 只能发现损坏，不证明来源。
- 导出按内容根记录分卷，每卷至多 80 个根、根对象合计至多 32 MiB；引用的正文、快照和图标另计。每次目录扫描最多 64 次列表请求。正文快照与发布端共用 6 MiB + 16 KiB 上限；超过 32 MiB 的原图单独分卷，其余单条 2 MiB。按最坏请求次数预留余量，不保证不触及 [Workers CPU、内存等限制](https://developers.cloudflare.com/workers/platform/limits/)。超出扫描预算或反复中断时，停止编辑，改由运维对私有 R2 做独立的内容快照，禁止拿残卷恢复。

## 在空白本地 R2 演练

仅处理本人从本站导出的可信备份。使用仓库锁定依赖（已运行 `npm ci`）、Node.js 22.19+ 和 Python 3，**从项目根目录运行**。将 `SOURCE` 设为只包含一份完整备份的目录（一个或一组 ZIP）。命令不会联系线上桶；本机须有足够空间存储两份数据。每次使用新的私有目录，失败就停下，不可复用半成品。

以下命令按清单核对卷号、总数、组标识、唯一键、内容路径和元数据白名单、ZIP CRC、字节数与 SHA-256；不按压缩包文件名解压。全部通过后才写入独立 Miniflare 桶，关闭重开并逐个回读。记录内容与元数据比对通过后才能验收。

```bash
export SOURCE='/请替换为本次备份目录的绝对路径'
(
set -eu
umask 077
: "$SOURCE"
mkdir -p target/local-qa
drill=$(mktemp -d "$PWD/target/local-qa/recovery.XXXXXXXX")
echo "本次演练：$drill"
python3 -I - "$SOURCE" "$drill" <<'PY'
import hashlib, json, re, sys, zipfile
from pathlib import Path

src, out = map(Path, sys.argv[1:])
files = list(src.glob("*.zip"))
assert files and __debug__
ident = r"[0-9a-f]{32}"
section = r"(?:articles|shorts)"
rules = [
    (rf"drafts/{section}/{ident}", "title summary updated revision date authors image_refs"),
    (rf"bodies/{section}/{ident}/{ident}\.md", ""),
    (rf"publication/state/{section}/{ident}\.json",
     "visible image_refs characters words title summary slug authors published_at first_published_at date updated short_body"),
    (rf"publication/names/{section}/(?!(?:calendar|{ident})\.json)[a-zA-Z0-9_-]{{1,100}}\.json", ""),
    (rf"publication/snapshots/{section}/{ident}/{ident}\.json", ""),
    (rf"media/{ident}\.(?:png|jpg|gif|webp|avif|bmp|ico)", "filename width height layout_size"),
    (rf"media/{ident}\.(?:png|jpg|gif|webp|avif|bmp|ico)\.gallery\.json", "membership"),
    (rf"author-avatar/{ident}\.json", "profile"),
    (r"site/(?:draft|current)\.json", ""),
    (rf"site/icons/{ident}/original\.png", "source"),
    (rf"site/icons/{ident}/(?:32|180|192|512)\.png", ""),
]
group, numbers, index = None, set(), {}
for file in files:
    with zipfile.ZipFile(file) as z:
        names = z.namelist()
        assert names[-1] == "manifest.json" and len(set(names)) == len(names)
        assert all(i.compress_type == zipfile.ZIP_STORED and not (i.flag_bits & 1) for i in z.infolist())
        m = json.loads(z.read("manifest.json"))
        assert m["format"] == "imaginarium-private-backup"
        if m["schema_version"] == 1:
            assert len(files) == 1 and "volume" not in m
        else:
            assert m["schema_version"] == 2
            v = m["volume"]
            group = group or v["set_id"]
            assert re.fullmatch("[0-9a-f]{64}", group) and v["set_id"] == group
            assert v["total"] == len(files) > 1 and type(v["number"]) is int
            assert 1 <= v["number"] <= v["total"] and v["number"] not in numbers
            numbers.add(v["number"])
        assert len(names) == len(m["records"]) + 1
        for r in m["records"]:
            k = r["path"]
            assert k not in index and k.startswith("studio/v1/") and len(k) <= 150
            fields, = [a.split() for pattern, a in rules if re.fullmatch(pattern, k[10:])]
            meta = r.get("custom_metadata", {})
            assert isinstance(meta, dict) and set(meta) <= set(fields)
            assert sum(len(a.encode())+len(b.encode()) for a,b in meta.items()) <= 4096
            size = r["size"]
            limit = (10 << 20 if "filename" in fields else (6 << 20) + 16384
                     if "/snapshots/" in k else 2 << 20)
            name = "records/" + k
            assert size == z.getinfo(name).file_size <= limit
            data = z.read(name)
            assert hashlib.sha256(data).hexdigest() == r["sha256"]
            (out / str(len(index))).write_bytes(data)
            index[k] = [r["sha256"], size, meta]
(out / "index.json").write_text(json.dumps(list(index.items())), encoding="utf8")
print("已核对 ZIP：", len(files), "记录：", len(index))
PY
node - "$drill" <<'JS'
const { Miniflare } = require("miniflare");
const { readFileSync: read } = require("node:fs");
const { createHash } = require("node:crypto");
const assert = require("node:assert/strict");
(async () => {
const dir = process.argv[2];
const rows = JSON.parse(read(dir+"/index.json", "utf8"));
const config = {
  name: "local-recovery", compatibilityDate: "2026-12-08",
  manifest: {mainModule: "index.js", modules: {
    "index.js": {type: "esm", contents: "export default {fetch(){return new Response(null,{status:404})}}"}
  }},
  env: { STUDIO_BUCKET: {type:"r2", name:"imaginarium-recovery"} }
};
const open = () => new Miniflare({host:"127.0.0.1", cf:false, telemetry:{enabled:false},
  resourcePersistencePath:dir+"/state/v3", workers:[{config}]});
const sha = bytes => createHash("sha256").update(bytes).digest("hex");
for (const write of [true, false]) {
  const mf = open();
  try {
    const b = await mf.getR2Bucket("STUDIO_BUCKET");
    if (write) assert.equal((await b.list({limit:1})).objects.length, 0);
    for (const [i,[key,[hash,length,metadata]]] of rows.entries()) {
      if (write) {
        const bytes = read(dir+"/"+i);
        assert.equal(sha(bytes),hash);
        assert(await b.put(key,bytes,{customMetadata:metadata, onlyIf:{etagDoesNotMatch:"*"}}));
      } else {
        const obj = await b.get(key);
        assert.equal(obj.size,length);
        assert.equal(sha(Buffer.from(await obj.arrayBuffer())),hash);
        assert.deepEqual(obj.customMetadata,metadata);
      }
    }
  } finally { await mf.dispose(); }
}
console.log("空桶写入、重启、逐条回读通过：",rows.length);
})().catch(e=>{ console.error(e); process.exitCode=1; });
JS
)
```

## 切换前的验收和回退

1. 检查输出条数和预期一致。演练目录中的 `index.json` 按顺序保存对象键、SHA-256、长度和元数据，对应文件从 `0` 编号；本地 R2 数据在 `state/v3`。在独立工作副本将 `STUDIO_BUCKET` 绑定为 `imaginarium-recovery`，仅设临时本地管理凭据。使用同版构建和 `npx --no-install wrangler dev --local --ip 127.0.0.1 --local-protocol https --persist-to "演练目录/state"`，不要传 `--remote`，不要部署该副本。
2. 查看文章正文和旧链接、短记、作者和图标；撤回稿不得公开；在 Studio 核对稿件编辑、图库原图、引用提示，以及旧版已隐藏图片没有重新出现。重新导出并在另一空目录重复核对，逐键比较两次清单的大小、SHA-256 与元数据。R2 上传时间和版本号会改变，不要求组标识相同。全部通过后清理演练目录和临时凭据；不要把它们放进仓库或公开目录。
3. **实际灾备是另一次独立操作**。先停止写入，保留旧桶和旧发布版本。只向新建、无公开入口、未接业务的私有空桶恢复；仅授予该桶所需权限。逐条按清单原键写入原字节和原 `custom_metadata`，用 R2 绑定 `onlyIf.etagDoesNotMatch="*"` 或 [S3 PutObject 的原子条件 `If-None-Match: *`](https://developers.cloudflare.com/r2/api/s3/api/) 禁止覆盖。遇冲突、缺卷或非 ASCII 元数据无法无损传输时立即停止，不能跳过或改名。重做全量回读和业务验收后再切换绑定，恢复写入前先确认新版本可用；失败则恢复旧绑定和旧版本。切换后若已有新写入，须先保存并核对差异，不能直接回退丢稿。无网站在线导入或覆盖恢复入口。

## 图片写入或删除中断

若 Studio 提示图片操作未能确认，先重新打开图库核对图片是否仍在。照片可能已按确认请求永久删除，不能用刷新失败推断成没删。服务器若保留了正在操作的保护记录（键前缀 `studio/v1/control/media/`），不会按时间自动解除。不要给这些键配置自动到期，也不要按前缀批量清空。持续无法写入或删除时，先停止相关写入，核对 R2 中的原图、全部草稿和已发布引用，以及 Worker 的请求结果；不能证明没有在途操作时，不要移除保护记录或再次删除原图。已有备份可按上文恢复到独立空桶做核对，不能直接覆盖现用桶。
