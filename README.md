# Telecom Toolbox

面向 Windows 10/11 的离线通信诊断工具。当前为 Phase 3，支持本地案例、后台导入、完整性校验、只读预览、FreeSWITCH 日志和明文 SIP/SDP 解析。知识库可独立验证。

## 查看 SIP / SDP

导入 [合成双报文样本](fixtures/sip/multimedia/input.sip)，点击「SIP / SDP」。在「连续 SIP」中展开 SIP 头字段，或查看会话、音频和视频段。点击字段可核对原始字节。点击「下一条」可查看 200 OK。

连续模式按 Content-Length 分帧，遇到不可靠的边界会显示原因并停止。确认整个文件只包含一条 SIP 时，可切换到「单条 SIP」使用文件末尾补足缺失的边界。纯 SDP 文本选择「独立 SDP」，扩展名为 .sdp 时默认选择此模式。本阶段的输入是从起始行开始的明文报文，带日志前缀的混合跟踪文件须先整理出原始报文。

## 查看 FreeSWITCH 日志

导入日志后，点击文件旁的「解析日志」。可先用 [合成样本](fixtures/freeswitch/knowledge-baseline/input.log) 试用。选择级别，输入通道 UUID 片段或正文关键词，点击「筛选」。点击某条记录的 UUID 可直接限定当前通道，点击行号可从对应字节打开原文。关闭视图即结束本次读取。

默认 UTF-8，支持切换 GBK。时间缺少时区时保留原值，也可指定固定 UTC 偏移。时间字段有 UTC 换算结果时，悬停可查看 UTC 纳秒。选择「合并缩进续行」会将以空格或制表符开头的续行归入上一条已识别的日志。更改选项后点击「筛选」生效。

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
