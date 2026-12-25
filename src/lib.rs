pub mod simd;

#[inline]
fn is_ws(c: u8) -> bool {
    matches!(c, b' ' | b'\n' | b'\r' | b'\t')
}

/// 调整分块点，保证定界符与其关联空白不会被切开。
pub fn adjust_boundary(input: &[u8], e: usize, prev: usize) -> usize {
    let n = input.len();
    let mut e = e.min(n).max(prev);

    for _ in 0..1000 {
        let old = e;

        // (a) 不切分 \x 序列
        if e > 0 && e < n && input[e - 1] == b'\\' {
            let c = input[e];
            if c == b'(' || c == b')' || c == b'[' || c == b']' {
                e += 1;
            }
        }

        // (b) \( 或 \[ 后的空白归前块
        if e >= 2
            && e <= n
            && input[e - 2] == b'\\'
            && (input[e - 1] == b'(' || input[e - 1] == b'[')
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
                && (input[ws_start - 1] == b'(' || input[ws_start - 1] == b'[');

            let before_close = ws_end + 1 < n
                && input[ws_end] == b'\\'
                && (input[ws_end + 1] == b')' || input[ws_end + 1] == b']');

            e = if after_open {
                ws_end
            } else if before_close {
                ws_start
            } else {
                ws_end
            };
        }

        // (d) e 位于 \) / \] 且前面是空白：整段归后块
        if e > 0
            && e < n
            && input[e] == b'\\'
            && e + 1 < n
            && (input[e + 1] == b')' || input[e + 1] == b']')
            && is_ws(input[e - 1])
        {
            let mut ws_start = e;
            while ws_start > prev && is_ws(input[ws_start - 1]) {
                ws_start -= 1;
            }

            let after_open = ws_start >= 2
                && input[ws_start - 2] == b'\\'
                && (input[ws_start - 1] == b'(' || input[ws_start - 1] == b'[');

            if !after_open {
                e = ws_start;
            }
        }

        e = e.min(n).max(prev);
        if e == old {
            break;
        }
    }
    e
}