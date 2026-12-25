# Telecom Toolbox

面向 Windows 10/11 的离线通信诊断工具。当前为 Phase 1，支持本地案例、后台文件导入、完整性校验和只读预览。FreeSWITCH 知识库可独立验证。

## 案例与导入

1. 启动桌面程序，选择「新建案例」，填写名称。
2. 选择「导入文件」，在系统对话框中选择本地文件。导入时保留源文件，并在应用数据目录生成副本。每次同时处理一个文件，复制及校验期间可取消。
3. 打开「预览」查看 SHA-256、字节范围和内容。每页最多 16 KiB，支持 UTF-8 文本与十六进制切换。跨页截断的多字节字符可能显示为替换符，可切换到十六进制核对。
4. 已归档案例可以查看或恢复。数据库与副本位于 `%LOCALAPPDATA%\com.telecomtoolbox.desktop\workspace`。归档保留全部数据。

## 本地开发

在 Windows x64 上安装 Visual Studio C++ 桌面工具、Windows SDK、WebView2、Rustup MSVC、Node 24.14.1 和 pnpm 11.25.0。使用 PowerShell 7 在项目根目录运行。首次准备工具链和依赖需要访问软件源。

```powershell
rustup toolchain install 1.94.0 --profile minimal --component rustfmt,clippy
pnpm install --frozen-lockfile
cargo fetch --locked --target x86_64-pc-windows-msvc
./scripts/verify.ps1 -Mode Full -Offline
pnpm desktop
```

使用项目内工具链时，先在当前 PowerShell 会话运行 `. ./scripts/local-rust.ps1`。验证脚本会自动检测该目录。Full 构建完成后可直接运行 `./target/debug/telecom-toolbox.exe` 查看嵌入本地页面的桌面窗口。开发服务器仅监听回环地址，开发与嵌入式构建使用不同的资源来源。

| 文档 | 内容 |
| --- | --- |
| [AGENTS.md](AGENTS.md) | Codex 多轮协作及工程约束 |
| [架构](docs/architecture.md) | 目录、依赖、接口、平台决策 |
| [本地存储](docs/storage.md) | 数据模型、原件提交、迁移 |
| [解析器](docs/parsers.md) | 流式契约、数据定位及覆盖 |
| [诊断](docs/diagnostics.md) | 关联、规则、分类、证据和版本 |
| [阶段计划](docs/roadmap.md) | Phase 0–7 范围及验收 |
| [验证](docs/verification.md) | 统一验证脚本和样本管理设计 |
| [环境](docs/environment.md) | 工具要求、当前盘点及检查清单 |
| [知识库](docs/knowledge/README.md) | FreeSWITCH 来源、离线知识包、核验与维护 |
