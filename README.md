# Imaginarium

个人文章和短记站，带独立的 Studio 写作入口。

[![Deploy to Cloudflare](https://deploy.workers.cloudflare.com/button)](https://deploy.workers.cloudflare.com/?url=https://github.com/RS-Imagine/Imaginarium/tree/deploy-template)

## 首次部署

1. 在 Cloudflare [开通 R2](https://developers.cloudflare.com/r2/get-started/)，确认账户已有 [workers.dev 子域](https://developers.cloudflare.com/workers/configuration/routing/workers-dev/)。点击按钮，选择新仓库、新 Worker 名和**全新私有 R2 桶**。不要开放桶的公共访问。
2. 在 Worker 秘密输入区设置 `IMAGINARIUM_STUDIO_USERNAME`（无空白，最多 64 字节）和 `IMAGINARIUM_STUDIO_PASSWORD`（建议用密码管理器生成 24 位以上随机密码，至少 16 个字符、6 种不同字符，最多 256 字节）。不要写入仓库或构建变量。
3. 确认导入的是 `deploy-template`，仓库根目录构建命令为 `npm run build`，部署命令为 `npm run deploy`。可选的 `IMAGINARIUM_CUSTOM_DOMAIN` 留空即可使用 `workers.dev`。部署后从控制台打开分配的 HTTPS 地址，进入 `/studio/` 登录。

没有默认凭据。若导入未提示秘密，请在新 Worker 的 Settings → Variables and Secrets 添加以上两项 Secret 后重新部署。配置缺失时站点返回 503。

## 以后改用自己的域名（可选）

1. 在同一账户里选一个[已激活区域中的空闲主机名](https://developers.cloudflare.com/workers/configuration/routing/custom-domains/)，确认没有 CNAME、其他服务或路由冲突。Cloudflare 将为它配置 DNS 和证书。请先确认部署身份有 Worker 编辑权限和目标区域的 [Workers Routes 写权限](https://developers.cloudflare.com/workers/authorization/workers/)。不要把管理令牌交给站点。
2. 在同一 Worker 的 Settings → Build → Build variables and secrets 中新增并**持续保留**构建变量 `IMAGINARIUM_CUSTOM_DOMAIN`。例如填 `notes.example.org`，换成你自己的单个 ASCII 域名，不加协议、端口、通配符、斜线或空格。推荐通过构建变量启用绑定。部署也会读取仓库 `wrangler.json` 中同名 `vars` 字段。若导入时填写，只有该值写入仓库配置后，部署才能从文件读取。仅在 Worker 的运行时设置中填写不会绑定域名。[Deploy Buttons](https://developers.cloudflare.com/workers/platform/deploy-buttons/) · [Workers Builds 变量](https://developers.cloudflare.com/workers/ci-cd/builds/configuration/#environment-variables)
3. 确认原 Worker 名和私有桶不变，使用以上两个 npm 命令重新触发一次完整生产构建。部署脚本仅声明这一个自定义域，同时显式关闭 `workers.dev` 和预览 URL。若部署身份没有管理域名的权限，可由有权限的管理员先在 Domains & Routes 绑定同一主机，再使用相同构建变量和脚本完成部署。单独在控制台绑定域名不会保证关闭旧地址。
4. 在 Domains & Routes 确认新域证书已生效、旧入口已关闭。访问新网址并重新登录，更新订阅地址。切换可能有短暂中断，旧域没有自动跳转。已有稿件里手写的绝对链接不会自动改写。

**后续部署仍需使用 `npm run deploy`。** 已设置的构建变量优先。显式空字符串启用 `workers.dev`，即使仓库配置了域名。删除构建变量则回退到仓库配置。若控制台不保留空构建变量，可同时清空仓库字段并移除构建变量。直接执行 `wrangler deploy` 会绕过生成步骤，可能重新开启旧入口。不要把此模板用于需要同时维护多条路由的 Worker。
