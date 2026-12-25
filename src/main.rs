use fastreplace::{adjust_boundary, simd};
use memmap2::MmapOptions;
use rayon::prelude::*;
use std::fs::File;
use std::io::Write;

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
            assert_eq!(written, out_lens[t], "internal length mismatch");
        });
    }

    // 写出
    let mut out_file = File::create(output_path).expect("create output");
    out_file.write_all(&out).expect("write");
}