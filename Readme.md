# fastreplace

高性能文本替换工具，用于将 LaTeX 数学定界符转换为 Markdown 格式，并清理公式定界符周围的空白。

## 替换规则

| 输入 | 输出 | 空白处理 |
|------|------|----------|
| `\(` | `$` | 删除其后紧跟的空格、换行、Tab |
| `\)` | `$` | 删除其前紧跟的空格、换行、Tab |
| `\[` | `$$` | 删除其后紧跟的空格、换行、Tab |
| `\]` | `$$` | 删除其前紧跟的空格、换行、Tab |

示例：

```text
\( x \)        -> $x$
\[  x  \]      -> $$x$$
\(\n\t x \n\)  -> $x$
```

## 用法

```bash
fastreplace <input> <output>
```

## 实现

- **两遍并行**：第一遍统计每块缩短字节数，第二遍无锁并行写入独立输出区间。
- **边界安全**：分块点自动调整，保证任意定界符与其关联空白完整落在同一块内，多线程结果与单线程逐字节一致。
- **SIMD 快路径**：x86_64 运行时检测 AVX2，aarch64 使用 NEON；连续无 `\` 段落直接整块拷贝。
- **零拷贝读取**：使用 `memmap2` 映射输入文件；并行调度使用 `rayon`。

## 构建

```bash
cargo build --release
```

目标平台：

- `x86_64-unknown-linux-gnu`（`.cargo/config.toml` 配置使用 `mold` 链接）
- `x86_64-apple-darwin`（`cargo zigbuild`）
- `aarch64-apple-darwin`（`cargo zigbuild`）