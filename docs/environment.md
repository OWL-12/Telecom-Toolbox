# Windows 开发环境清单

## Phase 2 增量依赖

FreeSWITCH 文本解析使用 encoding_rs 0.8.44、regex 1.13.2、time 0.3.55 和 memchr 2.8.4。由 Cargo.lock 固定，按根目录指引预热后可离线构建。基准使用临时文件和 SHA-256，需要至少 2 GiB 临时空间。

## Phase 1 增量依赖

SQLite 使用 rusqlite 0.37.0 的 bundled 特性，由 MSVC 编译。文件选择使用 rfd 0.15.4，SHA-256 使用 sha2 0.11.3，临时文件提交使用 tempfile 3.27.0。桌面 TypeScript 通过 @tauri-apps/api 2 调用本地命令。具体版本见两套锁文件，依赖预热与离线验证步骤见 [项目入口](../README.md)。

## Phase 0 开发机

Windows build 26300，VS 18.8 的 C++ 工具位于 D 盘，Windows SDK 10.0.26100.0。Rust 1.94.0 x86_64-pc-windows-msvc 已通过本地编译和链接探针。项目私有 Rust 工具链和缓存位于忽略目录 `.tools`。本机通过 rsproxy.cn 镜像预热 Windows crate 缓存，标准 checkout 使用 Cargo 默认软件源。工具链组件使用官方清单中的 SHA-256 校验。

Node 24.14.1、pnpm 11.25.0、React 19.3.1、TypeScript 5.9.3、Vite 7.3.8、Vitest 4.1.12、jsdom 28.1.0、Tauri 和 CLI 2.13.1。Vitest 采用已通过组件测试的 4.x 组合。当前 pnpm 由 Codex 环境提供。其他开发机按根目录 README 引导。

## Harness 初始盘点（历史）

| 检查项 | 结果 |
| --- | --- |
| 初始工作目录 | `F:/programming/freeswitch/zitswitch`，已有 FreeSWITCH 相关文件，Git 未识别为仓库。未修改其文件 |
| 交付目录 | `F:/programming/freeswitch/Toolbox`，检查时为空，Git 未识别为仓库 |
| 系统 | Windows 注册表报告 26H2，build 26300。目标系统兼容性待实机验证 |
| shell / Git / Node | PowerShell 7.7.0，Git 2.53.0.windows.2，Node v24.14.1 |
| pnpm | 11.25.0，可执行入口来自当前 Codex runtime，需验证独立命令行可用 |
| Rust | PATH 未发现 `rustup`、`rustc`、`cargo`，常规用户 cargo bin 也未列出工具 |
| MSVC | `vswhere` 检出含 x86/x64 C++ 工具的 VS 实例 18.8.12009.203。普通 shell 未发现 `cl`。SDK 未从默认 Include 路径确认 |
| WebView2 | 常见安装目录中发现 158/159 系列目录。活动运行时和 Tauri 启动待实测 |

## Phase 0 检查清单

| 检查 | 要求与确认方法 |
| --- | --- |
| Windows | Windows 10 22H2 与 Windows 11 x64 验收机，开发机使用可运行当前 MSVC 的 Windows。用系统信息核对实际版本和架构 |
| Git / PowerShell | 建议 Git 2.50+、PowerShell 7.4+，以 `git --version` 和 `$PSVersionTable.PSVersion` 核对 |
| MSVC / Windows SDK | 通过 Visual Studio Installer 安装 Desktop development with C++、x64 MSVC 和 Windows SDK。基线为 VS 2022 17.14 或已验证的更新工具链，SDK 10.0.22621.0 或更新。检查 VS Developer Shell 中的 `cl`、链接器、SDK，并跑链接探针 |
| Rust | 通过 rustup 安装 stable MSVC，目标 `x86_64-pc-windows-msvc`，组件 `rustfmt`、`clippy`。以 `rustc -Vv` 和 `rustup show active-toolchain` 核对，按选定依赖的 MSRV 取满足要求的版本并在 `rust-toolchain.toml` 固定完整版本 |
| Node / pnpm | 候选 Node 24.x 与 pnpm 11.x，安装独立发行版并从普通终端核对。固定 Node 补丁版本与 `packageManager` 中的 pnpm 完整版本，使用冻结锁文件 |
| Tauri 与前端 | Tauri Rust/CLI/API 系列 2，React 19、TypeScript 5、Vite 7、Vitest 5、React Testing Library 16。jsdom 选支持 Node 24 的版本。Phase 0 在干净环境记录完整解析版本及验证结果，两套锁文件入库 |
| SQLite | 优先 `rusqlite` bundled；Phase 0 选兼容版本并由 Cargo 锁定，记录运行时 SQLite 版本与编译选项 |
| WebView2 / 安装器 | 使用受支持的 Evergreen Runtime，记录活动版本。Phase 7 锁定 NSIS 构建及离线安装器版本。构建时预热打包工具缓存，并记录来源与版本 |
| 独立验证 | 普通终端完成项目命令、VS Developer Shell 完成原生探针、断网 VM 完成空壳验证。记录开发联网引导和离线运行所用环境 |

本轮只盘点环境。第三方工具的精确补丁组合在 Phase 0 实测后纳入版本文件。运行产品无需 Node、Rust、Git、Wireshark、Npcap 或 SQLite CLI。

[Tauri Windows 开发先决条件](https://v2.tauri.app/start/prerequisites/) · [Tauri Windows 安装器](https://v2.tauri.app/distribute/windows-installer/) · [Vitest 版本迁移说明](https://vitest.dev/guide/migration/)

