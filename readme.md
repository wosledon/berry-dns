## Berry DNS

Berry DNS 是用 Rust 编写的教学 / 实验性 DNS 服务器与解析器实现，目标是提供一个小巧、可扩展、可测试的实现，帮助理解 DNS 报文、递归解析、缓存策略与并发模型。

状态
- 草稿 / 进行中 — 仓库包含设计文档和最小实现骨架，位于 `src/`。

主要特性（目标）
- UDP/TCP 上的 DNS 报文发送/接收（RFC 1035 基础）。
- 递归解析（支持上游转发）与简单权威 zone 支持（静态 zone）。
- 本地缓存（TTL 驱动）与并发合并（query coalescing）。

快速开始（本机开发）

1) 构建：

```powershell
cargo build --release
```

2) 运行：

```powershell
# 默认示例：在非特权端口 5353 启动
cargo run --release
```

注意：直接绑定到 53 端口在多数系统上需要特权，建议在开发时使用非特权端口（例如 5353）或使用端口转发。

3) 测试：

```powershell
cargo test
```

配置
- 项目提供简单的 `Config` 结构（见 `src/config.rs`），未来会支持通过 TOML/JSON 文件加载。示例（docs/design.md 中也有）：

```toml
bind = ["127.0.0.1:5353"]

[upstream]
servers = ["8.8.8.8:53"]
timeout_ms = 2000

[cache]
size = 10000
enable_negative = true
```

设计与文档
- 项目设计与实现路线：`docs/design.md`

开发者指南
- 模块划分（概要）
	- `src/codec.rs`：DNS 报文解析与序列化（当前为精简实现，支持 header + question）。
	- `src/server.rs`：网络监听（UDP）与请求分发。
	- `src/resolver.rs`：解析器逻辑（authority -> cache -> upstream）。
	- `src/cache.rs`：简单的 TTL 缓存实现（dashmap）。
	- `src/config.rs`：运行时配置结构。

- 运行本地集成测试（非特权端口）：

```powershell
# 在 CI 或本地，运行所有测试
cargo test -- --nocapture
```

贡献
- 欢迎 issue 和 PR。请在提交实现前先打开 issue 讨论设计和边界条件。
- 代码风格：使用 Rust 2021 edition，尽量遵循 idiomatic Rust。PR 包含测试并通过 `cargo test`。

许可
- 当前仓库未放置 LICENSE 文件。请在准备公开发布时选择合适许可证（例如 MIT 或 Apache-2.0）并在仓库根目录添加 `LICENSE` 文件。

联系方式
- 在仓库中打开 issue 或通过 PR 讨论实现细节。

后续计划（供参考）
- 完善 `codec`（支持压缩、更多 RR 类型）。
- 实现完整的递归解析（TC -> TCP 回退、CNAME 处理、最大递归深度）。
- 添加 HTTP metrics 端点、速率限制与更丰富的权威 zone 支持。
