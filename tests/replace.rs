use fastreplace::simd::{count_shrink, process_block};

fn transform(input: &[u8]) -> Vec<u8> {
    let shrink = count_shrink(input);
    assert!(shrink <= input.len(), "shrink larger than input");

    let out_len = input.len() - shrink;
    let mut out = vec![0u8; out_len];
    let written = process_block(input, &mut out);

    assert_eq!(
        written,
        out_len,
        "count_shrink/process_block mismatch for {:?}",
        String::from_utf8_lossy(input)
    );
    assert!(!out[..written].contains(&0), "output contains NUL byte");

    out.truncate(written);
    out
}

#[test]
fn inline_math_trims_whitespace() {
    assert_eq!(transform(b"\\(x\\)"), b"$x$");
    assert_eq!(transform(b"\\(  x  \\)"), b"$x$");
    assert_eq!(transform(b"\\(\n\t x \r\n\\)"), b"$x$");
    assert_eq!(transform(b"a \\( x \\) b"), b"a $x$ b");
    assert_eq!(transform(b"\\(a b\\)"), b"$a b$");
}

#[test]
fn display_math_trims_whitespace() {
    assert_eq!(transform(b"\\[x\\]"), b"$$x$$");
    assert_eq!(transform(b"\\[ \n\t x \r\n \\]"), b"$$x$$");
}

#[test]
fn empty_formula() {
    assert_eq!(transform(b"\\(  \\)"), b"$$");
    assert_eq!(transform(b"\\[\n\\]"), b"$$$$");
}

#[test]
fn plain_text_and_incomplete_delimiters() {
    assert_eq!(transform(b"hello world\n"), b"hello world\n");
    assert_eq!(transform(b"abc\\"), b"abc\\");
    assert_eq!(transform(b"abc\\("), b"abc$");
    assert_eq!(transform(b"a\\)b"), b"a$b");
    assert_eq!(transform(b""), b"");
}

#[test]
fn multiple_and_adjacent_formulas() {
    assert_eq!(
        transform(b"a\\(x\\)b\\[y\\]c"),
        b"a$x$b$$y$$c"
    );
}

#[test]
fn non_math_backslashes_preserved() {
    assert_eq!(
        transform(b"\\alpha + \\beta"),
        b"\\alpha + \\beta"
    );
    assert_eq!(transform(b"line\\\\next"), b"line\\\\next");
}

#[test]
fn tail_non_backslash_paren_not_replaced_regression() {
    // 回归测试：尾部不足 SIMD 宽度时，非 '\' 后面的 '(' 不能被当成 \(
    let mut src = vec![b'a'; 40];
    src.extend_from_slice(b"(x)");

    let out = transform(&src);
    assert_eq!(out, src);
    assert!(!out.contains(&0));

    // 小输入同样验证
    assert_eq!(transform(b"foo(bar) [baz]"), b"foo(bar) [baz]");
}

#[test]
fn large_input_crosses_simd_blocks() {
    let prefix = "lorem ipsum dolor sit amet ".repeat(4);
    let input = format!("{prefix}\\( x \\){prefix}\\[ y \\]{prefix}");
    let expected = format!("{prefix}$x${prefix}$$y$${prefix}");

    let out = transform(input.as_bytes());
    assert_eq!(out, expected.as_bytes());
    assert!(!out.contains(&0));
}