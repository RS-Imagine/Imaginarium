# Imaginarium

个人文章和短记站，带独立的 Studio 写作入口。

[![Deploy to Cloudflare](https://deploy.workers.cloudflare.com/button)](https://deploy.workers.cloudflare.com/?url=https://github.com/RS-Imagine/Imaginarium/tree/deploy-template)

开始前，请确认 Cloudflare 账户已[开通 R2](https://developers.cloudflare.com/r2/get-started/)，并记下 Workers & Pages 中的 [workers.dev 子域](https://developers.cloudflare.com/workers/configuration/routing/workers-dev/)。导入会在你自己的 Git 账户中复制模板。

1. 选择新仓库、新 Worker 名和一个**全新的私有 R2 桶**。请勿复用已有站点或桶，也不要开放桶的公共访问。
2. 在 `STUDIO_ORIGIN` 填写完整站点来源。例如 Worker 名为 `my-notes`、账户子域为 `my-space` 时，填写 `https://my-notes.my-space.workers.dev`。换成自己的小写名称，结尾不加斜线。改名后也要更新来源。
3. 在 Worker 秘密输入区设置 `IMAGINARIUM_STUDIO_USERNAME`（无空白，最多 64 字节）和 `IMAGINARIUM_STUDIO_PASSWORD`（建议用密码管理器生成 24 位以上随机密码，至少 16 个字符、6 种不同字符，最多 256 字节）。请保存好，不要写入仓库或构建变量。
4. 确认导入的是 `deploy-template`，构建与部署分别运行 `npm run build`、`npm run deploy`，再点击部署。完成后打开站点，前往 `/studio/` 登录。

没有默认账号或密码。若导入时未提示秘密，请在新 Worker 的 Settings → Variables and Secrets 补齐这两个 Secret 后部署。缺少配置会返回 503，来源不匹配会返回 421。请检查来源是否与浏览器地址的 HTTPS 域名完全一致。
