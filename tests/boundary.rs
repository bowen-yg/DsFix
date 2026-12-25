use fastreplace::{adjust_boundary, simd};

fn transform_single(input: &[u8]) -> Vec<u8> {
    let out_len = input.len() - simd::count_shrink(input);
    let mut out = vec![0u8; out_len];
    let written = simd::process_block(input, &mut out);
    assert_eq!(written, out_len);
    out
}

fn transform_blocks(input: &[u8], blocks: usize) -> Vec<u8> {
    let n = input.len();
    let blocks = blocks.max(1).min(n.max(1));

    let mut bounds = vec![0usize; blocks + 1];
    let step = n / blocks;
    for t in 1..blocks {
        let e = (t * step).max(bounds[t - 1]);
        bounds[t] = adjust_boundary(input, e, bounds[t - 1]);
    }
    bounds[blocks] = n;

    let mut out_lens = vec![0usize; blocks];
    for t in 0..blocks {
        let src = &input[bounds[t]..bounds[t + 1]];
        out_lens[t] = src.len() - simd::count_shrink(src);
    }

    let mut out_offs = vec![0usize; blocks + 1];
    for t in 0..blocks {
        out_offs[t + 1] = out_offs[t] + out_lens[t];
    }

    let mut out = vec![0u8; out_offs[blocks]];
    for t in 0..blocks {
        let src = &input[bounds[t]..bounds[t + 1]];
        let dst = &mut out[out_offs[t]..out_offs[t] + out_lens[t]];
        let written = simd::process_block(src, dst);
        assert_eq!(written, out_lens[t], "block {t} length mismatch");
    }

    out
}

#[test]
fn chunked_matches_single_block() {
    let input = b"start \\(  alpha \t \\) middle \\[\n beta \r\n \\] end \\(gamma\\) tail";

    let single = transform_single(input);
    for blocks in [1, 2, 3, 5, 8, 16] {
        assert_eq!(
            transform_blocks(input, blocks),
            single,
            "mismatch with {blocks} blocks"
        );
    }
}

#[test]
fn boundary_does_not_split_delimiter_sequence() {
    let input = b"aaa\\(   \\)bbb";

    for e in 0..input.len() {
        let b = adjust_boundary(input, e, 0);
        assert!(b <= input.len());

        if b > 0 && b < input.len() && input[b - 1] == b'\\' {
            assert!(!matches!(input[b], b'(' | b')' | b'[' | b']'));
        }
    }
}