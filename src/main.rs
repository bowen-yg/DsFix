mod simd;

use memmap2::MmapOptions;
use rayon::prelude::*;
use std::fs::File;
use std::io::Write;

#[inline]
fn is_ws(c: u8) -> bool {
    matches!(c, b' ' | b'\n' | b'\r' | b'\t')
}

/// 分块点智能调整：保证每个 `\[` / `\]` 与其关联空白完整落在同一块内。
/// 分块点智能调整：保证每个 `\(`/`\)`/`\[`/`\]` 与其关联空白完整落在同一块内。
fn adjust_boundary(input: &[u8], e: usize, prev: usize) -> usize {
    let n = input.len();
    let mut e = e.min(n).max(prev);

    for _ in 0..1000 {
        let old = e;

        // (a) 不切分 `\x` 序列
        if e > 0 && e < n && input[e - 1] == b'\\' {
            let c = input[e];
            if c == b'(' || c == b')' || c == b'[' || c == b']' {
                e += 1;
            }
        }

        // (b) `\[` 或 `\(` 后的空白归前块（保持“吞掉后置空白”在块内）
        if e >= 2
            && e <= n
            && input[e - 2] == b'\\'
            && (input[e - 1] == b'[' || input[e - 1] == b'(')
        {
            while e < n && is_ws(input[e]) {
                e += 1;
            }
        }

        // (c) e 位于空白中
        if e > 0 && e < n && is_ws(input[e]) {
            let mut ws_start = e;
            while ws_start > prev && is_ws(input[ws_start - 1]) {
                ws_start -= 1;
            }
            let mut ws_end = e;
            while ws_end < n && is_ws(input[ws_end]) {
                ws_end += 1;
            }
            let after_open = ws_start >= 2
                && input[ws_start - 2] == b'\\'
                && (input[ws_start - 1] == b'[' || input[ws_start - 1] == b'(');
            let before_close = ws_end + 1 < n
                && input[ws_end] == b'\\'
                && (input[ws_end + 1] == b']' || input[ws_end + 1] == b')');
            e = if before_close && !after_open { ws_start } else { ws_end };
        }

        // (d) e 位于 `\]` 或 `\)` 且前面是空白：整段归后块
        if e > 0
            && e < n
            && input[e] == b'\\'
            && e + 1 < n
            && (input[e + 1] == b']' || input[e + 1] == b')')
            && is_ws(input[e - 1])
        {
            let mut ws_start = e;
            while ws_start > prev && is_ws(input[ws_start - 1]) {
                ws_start -= 1;
            }
            e = ws_start;
        }

        e = e.min(n).max(prev);
        if e == old {
            break;
        }
    }
    e
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: {} <input> <output>", args[0]);
        std::process::exit(1);
    }

    let input_path = &args[1];
    let output_path = &args[2];

    let input_file = File::open(input_path).expect("open input");
    let file_len = input_file.metadata().expect("stat input").len() as usize;

    if file_len == 0 {
        File::create(output_path).expect("create output");
        return;
    }

    let mmap = unsafe { MmapOptions::new().map(&input_file).expect("mmap") };
    let input: &[u8] = &mmap;

    // 分块：每块至少 1 MiB，块数不超过线程数
    let num_threads = rayon::current_num_threads();
    let max_by_size = (input.len() / (1 << 20)).max(1);
    let num_blocks = num_threads.min(max_by_size).max(1);

    let mut bounds = vec![0usize; num_blocks + 1];
    let step = input.len() / num_blocks;
    for t in 1..num_blocks {
        bounds[t] = adjust_boundary(input, t * step, bounds[t - 1]);
    }
    bounds[num_blocks] = input.len();

    // 第一遍：统计每块缩短量
    let out_lens: Vec<usize> = (0..num_blocks)
        .into_par_iter()
        .map(|t| {
            let src = &input[bounds[t]..bounds[t + 1]];
            src.len() - simd::count_shrink(src)
        })
        .collect();

    let mut out_offs = vec![0usize; num_blocks + 1];
    for t in 0..num_blocks {
        out_offs[t + 1] = out_offs[t] + out_lens[t];
    }
    let out_len = out_offs[num_blocks];

    // 分配输出（vec![0u8; n] 对大块走 calloc，页面惰性零化，实际代价很低）
    let mut out = vec![0u8; out_len];

    // 第二遍：并行原地写入（每线程写独立区间，无竞争）
    {
        let out_ptr = out.as_mut_ptr() as usize; // 通过 usize 传递避免借用冲突
        (0..num_blocks).into_par_iter().for_each(|t| {
            let src = &input[bounds[t]..bounds[t + 1]];
            let dst = unsafe {
                std::slice::from_raw_parts_mut(
                    (out_ptr as *mut u8).add(out_offs[t]),
                    out_lens[t],
                )
            };
            let written = simd::process_block(src, dst);
            debug_assert_eq!(written, out_lens[t], "internal length mismatch");
        });
    }

    // 写出
    let mut out_file = File::create(output_path).expect("create output");
    out_file.write_all(&out).expect("write");
}