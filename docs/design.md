# Berry DNS — 设计文档

此文档提供实现一个小型 DNS 服务器/解析器（resolver）在 Rust 中的设计与实现路线。目标是做一份可运行、可测试、易扩展的实现，方便学习 DNS 协议、缓存策略、并发模型以及安全加固策略。

## 目标与范围

- 实现 UDP/TCP 上的 DNS 报文收发（RFC 1035）基本功能。
- 支持递归解析（从根开始或使用上游转发器）与权威响应（可加载静态区域文件）。
- 实现本地缓存（TTL 驱动）与并发查询合并（query coalescing）。
- 提供配置与运行时监控的简单接口（文件配置 +日志）。
- 包括单元测试与集成测试覆盖关键路径。

非目标：

- 不实现 DNSSEC 完整签名/验证（可作为后续扩展）。
- 不实现高级策略（如复杂 ACL、动态区域传输），除非作为插件。

## 合同（Contract）

- 输入：来自网络（UDP/TCP）的原始 DNS 报文（字节流）；配置文件（绑定地址、上游转发器、缓存大小、区域文件路径）。
- 输出：符合 RFC 的 DNS 响应报文；日志、指标。
- 成功标准：正确响应常见查询类型（A/AAAA/CNAME/MX/NS/SOA/TXT）、正确缓存与过期、对并发查询的响应时间合理（毫秒级）。

错误模式：

- 非法或截断的报文 — 返回格式错误（RCODE=FORMERR）或丢弃。
- 超时或上游错误 — 返回 SERVFAIL 或遵循配置的回退策略。

假设：

- 运行在受控环境（Linux/Windows）且能打开 UDP/TCP 53 端口或在非特权端口运行并由端口转发提供 53 服务。

## 项目结构建议

- `src/main.rs`：启动与配置解析，日志初始化，server 启动。
- `src/server.rs`：网络层，UDP/TCP 套接字监听、接收与发送。
- `src/codec.rs`：DNS 报文解析与序列化（query/response header + question/answer/resource records）。
- `src/resolver.rs`：递归解析器逻辑，查询上游、处理 CNAME、重试、超时。
- `src/authority.rs`：静态权威区域加载与查询（小型 zone parser）。
- `src/cache.rs`：本地缓存实现，基于 TTL 的过期策略，支持并发安全访问。
- `src/config.rs`：配置结构体与解析（serde + toml/json）。
- `tests/`：单元与集成测试。

尽可能在模块之间保持小接口，使用 trait 抽象 resolver/backends，方便测试替换与 mock。

## 核心数据结构（高层描述）

- DnsMessage：代表 DNS 报文，包含 Header、Questions、Answers、Authority、Additional 列表。
- Header：id, flags, rcode, counts。
- Question：name, qtype, qclass。
- ResourceRecord：name, type, class, ttl, rdata（根据类型枚举）。

实现提示：使用零拷贝或小对象（Vec<u8>）进行名字/标签解析，注意指针压缩（message compression）解析和序列化。

## 查询流程（递归解析器）

1. 接收请求，解析为 `DnsMessage`，验证格式。
2. 检查本地缓存（按问题 key：name+type+class）：如果命中且未过期，立即返回缓存响应（调整 TTL）。
3. 并发合并：如果正在为相同问题进行上游查询，则把当前请求加入等待队列，避免重复发起相同上游查询。
4. 发起上游查询：对上游服务器（root 或转发器）以 UDP 方式查询，若响应带有 TC 标志或报文被截断，则重试 TCP。
5. 处理上游响应：解析 RRs，存入缓存（respect TTL），处理 CNAME 链（可能递归查询下一个名字）。
6. 返回给客户端并记录必要的日志/指标。

注意边界：循环 CNAME、非常长的 CNAME 链、跨越不同 qclass（IN/CH）。应设最大递归深度（例如 8-10）。

## 缓存设计

- 使用基于哈希的缓存：key = (name, qtype, qclass) -> CachedEntry { records, expires_at }
- 支持并发读写：使用 tokio::sync::RwLock 或 dashmap；对于高并发，dashmap 性能更好。
- TTL 管理：在读取时计算剩余 TTL；可定期后台清理过期条目以释放内存。
- Negative caching：实现对 NXDOMAIN 的负缓存（SOA 的 MINIMUM/TTL 或默认短 TTL）。

并发合并（Query Coalescing）：

- 当第一个请求触发上游查询时，把后续同 key 的请求加入等待列表（例如 Vec<waker> 或 oneshot 通道集合），上游响应到达时一次性唤醒所有等待者并返回相同结果。

## 网络层与 IO

- 使用 Tokio 作为异步运行时（建议在 Cargo.toml 中依赖 `tokio`、`bytes`、`tracing`、`serde`、`toml`）。
- UDP：使用 `UdpSocket::recv_from` / `send_to`，注意原始报文大小和截断（RFC 6891）。
- TCP：实现基本的长度前缀帧解码/编码（两字节长度），以支持截断时切换到 TCP。
- 绑定接口：支持多个监听地址（例如 0.0.0.0:53, [::]:53）以及可配置端口。

## 安全与稳健性

- 防止缓存投毒：仅信任来自配置的上游/权威源；对来自未知源的响应谨慎缓存（基于源 IP 白名单或对查询 ID/校验）。
- 防止放大攻击：对单 IP 并发连接/查询速率限制，启用 UDP 报文大小限制与反射检测。
- 输入校验：严格解析名字、长度，以及压缩指针位置，避免整数溢出与内存读取越界。

## 配置示例（TOML）

```toml
# bind addresses
bind = ["0.0.0.0:5353"]

[upstream]
servers = ["8.8.8.8:53", "8.8.4.4:53"]
timeout_ms = 2000

[authority]
zones = ["/etc/berry-dns/zones/example.zone"]

[cache]
size = 10000
enable_negative = true
```

## 日志与指标

- 使用 `tracing` 提供结构化日志。
- 建议导出基本指标（请求计数、cache hits/misses、上游延迟分布、并发查询数）到简单的内存结构或通过 HTTP /metrics 端点（可选）。

## 测试计划

- 单元测试：`codec` 的报文解析序列化，zone 文件解析，cache 行为（过期、negative）。
- 集成测试：在 CI 中运行一个小型进程绑定到非特权端口（例如 5353），发起标准 DNS 查询（A/AAAA/CNAME 等），验证响应一致性与缓存行为。
- 负载测试（手动/后续）：使用 `dig` 或 `dnsperf` 在本地做并发压力测试，验证并发合并与速率限制。

自动化建议：在 `tests/` 编写 rust 集成测试，使用 `std::process::Command` 启动二进制，并通过 UDP/TCP 发送原始报文或调用系统 `dig`（如果可用）。

## 性能考虑

- 使用 Tokio 的多线程运行时与 dashmap 或 sharded cache 来降低锁争用。
- 复用 socket/线程，避免为每个请求 spawn 过多任务，使用任务池或 semaphore 限制上游并发量。

## 后续任务与路线图

短期（MVP）

1. 完成 `codec`（支持 A/AAAA/CNAME/NS/SOA/TXT/MX）并覆盖单元测试。
2. 实现 UDP 网络层与简单的 request -> resolver pipeline，不需要 cache 即可完成递归查询（使用上游转发器）。
3. 添加 cache 与并发合并逻辑。

中期

1. 支持 TCP、zone 文件作为权威数据源、negative caching。
2. 添加配置、日志、基本指标接口。

长期（可选）

1. DNSSEC 验证与签名。
2. 高级策略（ACL、速率限制管理 UI/HTTP API）。

## 验收标准

- 单元测试通过且覆盖 codec、cache 核心逻辑（本地运行 `cargo test`）。
- 能在非特权端口启动服务器并成功对 `example.com` 做出 A 记录解析（使用公共上游或权威 zone）。
- 缓存命中率可观察并在合理场景下工作（例如重复查询同一名字时 2 次查询中的第二次为命中）。
