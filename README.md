# NgxSwap

NgxSwap 是一个管理本机 Nginx 配置的桌面应用和 CLI。两个入口都能新增、修改、启停和删除站点或路由。CLI 还支持代理预设和上游组。桌面和 CLI 保存时都会校验配置，并在 NgxSwap 的 Nginx 运行时自动重载。

[项目首页](https://stardut.github.io/ngxswap/) · [下载 macOS 版](https://github.com/stardut/ngxswap/releases/latest)

## 项目与域名

桌面左侧列出项目，右侧按域名显示该项目的代理路由。多个项目可以在同一域名配置不同的匹配路径，NgxSwap 会按原有顺序把它们生成到同一个 Nginx 入口。监听、域名别名和证书在域名设置中编辑。域名和路由必须属于项目。停用项目会跳过该项目的路由。删除项目会同时删除该项目的路由与独占域名，仍由其他项目使用的域名会保留。

```sh
ngxswap projects set --name 示例项目
ngxswap projects list --json
ngxswap projects move --name 示例项目 --position 1
ngxswap projects move-domain --name 示例项目 --domain dev.example.test --position 1
ngxswap routes set --project 示例项目 --site demo.example.test --port 8081 \
  --pattern /series/ --target http://127.0.0.1:9080
ngxswap routes list --project 示例项目 --json
```

`projects set --rename-from <旧名称>` 重命名项目。`projects enable|disable|delete --name <项目>` 管理项目状态。新增域名或路由时需指定 `--project`。新增域名时可以指定 `--port`，项目路由默认用 80。向现有域名添加项目路由时沿用原监听设置。

## 配置位置

`~/Library/Application Support/NgxSwap/config.json` 是当前配置，包含站点、路由、代理预设、启用状态和附加指令。桌面端、脚本和外部 Agent 共用这份数据。

`~/Library/Application Support/NgxSwap/nginx/nginx.conf` 是供 Nginx 读取的生成文件。保存时先用选定的 Nginx 校验。校验或重载失败时，保存会报错，继续保留原配置。启动时会从当前配置重新生成运行文件。生成位置已有手写配置时，需先将它移走。

NgxSwap 启动实例时用 `-c` 指定生成配置，用 `-p` 指定同一目录。该目录下的 `nginx.pid` 和 `nginx.log` 对应该实例。已有 Nginx 实例可以共存，监听端口需要各自可用。

## CLI

```sh
ngxswap doctor --json
ngxswap sites set --project 示例项目 --name dev.example.test --port 8081
ngxswap routes set --project 示例项目 --site dev.example.test --matcher preferred-prefix --pattern /api/ \
  --target http://127.0.0.1:9080/api/ --directive 'proxy_set_header Host $host;'
ngxswap sites list --json
ngxswap routes list --site dev.example.test --json
ngxswap presets set --name local --target http://127.0.0.1:9081/api/
ngxswap routes target --site dev.example.test --matcher preferred-prefix --pattern /api/ --preset local
ngxswap preview
ngxswap validate
ngxswap start
ngxswap status --json
ngxswap stop
```

`preview --json` 返回当前结构化配置和生成结果。`validate` 单独校验当前配置。`start` 从当前配置启动，`stop` 会等待现有请求结束。

站点名称使用具体域名或主机名。路由匹配方式支持 `prefix`、`preferred-prefix`、`exact`、`regex` 和 `regex-ignore-case`。正则路由的代理目标填写协议和地址，省略 URI。

`sites set` 按域名创建或替换站点设置，保留该站点的路由。`routes set` 按站点、匹配方式和表达式创建或替换路由。调用时传入要保留的附加指令，每项使用一个 `--directive`，例如请求头、超时或 WebSocket 设置。`--disabled` 会将站点或路由保留在当前配置中，生成时跳过。

- `sites enable|disable|delete --name <域名>` 管理现有站点。编辑域名时，在 `sites set` 带上 `--rename-from <旧域名>`。
- `routes enable|disable|delete --site <域名> --matcher <匹配方式> --pattern <路径>` 管理现有路由。更改路由匹配方式或表达式时，`routes set` 可传 `--from-matcher`、`--from-pattern`。
- `routes target` 只替换当前代理目标，保留其余路由设置。选择预设会把该预设的地址写入路由，日后编辑或删除预设时，已经使用它的路由仍保留当前地址。
- `presets list|set|delete` 管理代理目标预设。

## 监听、HTTPS 和上游组

```sh
ngxswap sites set --project 示例项目 --name dev.example.test --alias www.dev.example.test \
  --listen '127.0.0.1:8081' --listen '127.0.0.1:8443 ssl' \
  --tls-certificate /absolute/path/dev.pem --tls-key /absolute/path/dev.key
ngxswap upstreams set --name dev_backend \
  --server '127.0.0.1:9080 weight=2' --server '127.0.0.1:9081 backup'
ngxswap routes set --project 示例项目 --site dev.example.test --pattern /api/ --target http://dev_backend \
  --advanced 'if ($request_method = OPTIONS) { return 204; }'
ngxswap routes move --site dev.example.test --pattern /api/ --position 1 --within-project
ngxswap sites move --name dev.example.test --position 1
ngxswap logs --lines 100
```

监听地址可填写端口、IPv4 或 IPv6 加端口，可附加 `ssl` 和 `default_server`。HTTPS 读取你指定的证书和私钥文件。证书原路径上的文件更新后，可用 `ngxswap reload` 重新读取当前配置。

CLI 可以用 `upstreams list|set|delete` 管理上游组。路由目标填写 `http://组名`。改名和删除上游组前，先更换引用它的路由及预设。站点、路由和上游组都可以使用 `--advanced` 添加完整 Nginx 片段，保留分号和花括号。结构化路由的 `proxy_pass` 由代理目标字段管理。

桌面「日志」和 `ngxswap logs` 读取独立 Nginx 实例的最近错误日志。

## 安装

将 DMG 里的 NgxSwap 拖入「应用程序」。在「设置」里可选择 Nginx 可执行文件，或在已安装 Homebrew 时安装 Nginx。CLI 对应 `ngxswap nginx use --path /absolute/path/nginx` 和 `ngxswap nginx install`。默认搜索对应 Mac 架构的 Homebrew 位置。

「设置 → 安装 CLI」会把随应用打包的 `ngxswap` 链接到 `~/.local/bin`。也可运行 `/Applications/NgxSwap.app/Contents/MacOS/ngxswap install-cli`。当前构建采用 ad-hoc 签名，首次打开可能需要在 macOS「隐私与安全性」中确认。

安装后，可在「设置 → 应用更新」检查新版，确认后下载安装并重启。

## 工程结构

- `apps/desktop/src` 使用 React 19、TypeScript、Vite 7 和 Tailwind CSS 4。
- `apps/desktop/src-tauri` 使用 Tauri 2 和 Rust。Tauri 命令和 Clap CLI 共用模型、持久化、渲染和生效逻辑。
- 用 pnpm 管理前端，用 Cargo 管理 Rust。桌面端通过 Tauri IPC 调用 Rust。

## 开发

```sh
pnpm install --frozen-lockfile
pnpm build
cargo build --locked --manifest-path apps/desktop/src-tauri/Cargo.toml --bin ngxswap
pnpm desktop:release
```

CLI 构建后位于 `apps/desktop/src-tauri/target/debug/ngxswap`。本机可用 `avenil start 'NgxSwap 桌面开发'` 启动桌面端。其他机器可以在 Avenil 中创建同名服务，工作目录指向仓库根目录，启动命令填 `pnpm desktop`。Tauri 会启动本地 Vite 开发服务，监听 `127.0.0.1:1431`。

调试构建可设置绝对路径 `NGXSWAP_TEST_WORKSPACE`，用于桌面端和 CLI 的隔离验收。

## 发布

将版本写入 `package.json`、`apps/desktop/package.json`、`Cargo.toml` 和 `tauri.conf.json`，同步更新锁文件，再为已合入 `main` 的提交推送同版本的 `vX.Y.Z` tag。GitHub Actions 会构建 Apple Silicon 安装包和签名更新包，发布到 GitHub Releases 后部署首页。

发布需要仓库 Actions secret `TAURI_SIGNING_PRIVATE_KEY`，必须与应用更新配置的公钥匹配。
