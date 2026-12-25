//! SIMD + 标量核心算法。第一遍 count_shrink，第二遍 process_block。
//!
//! 替换规则：
//!   \( -> $   并删除其后紧跟的空白（空格/换行/tab）
//!   \) -> $   并删除其前面紧跟的空白
//!   \[ -> $$  并删除其后紧跟的空白
//!   \] -> $$  并删除其前面紧跟的空白

#[inline]
pub fn count_shrink(input: &[u8]) -> usize {
    #[cfg(target_arch = "x86_64")]
    {
        if is_x86_feature_detected!("avx2") {
            unsafe { count_shrink_avx2(input) }
        } else {
            count_shrink_scalar(input)
        }
    }

    #[cfg(target_arch = "aarch64")]
    {
        unsafe { count_shrink_neon(input) }
    }

    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        count_shrink_scalar(input)
    }
}

#[inline]
pub fn process_block(src: &[u8], dst: &mut [u8]) -> usize {
    #[cfg(target_arch = "x86_64")]
    {
        if is_x86_feature_detected!("avx2") {
            unsafe { process_block_avx2(src, dst) }
        } else {
            process_block_scalar(src, dst)
        }
    }

    #[cfg(target_arch = "aarch64")]
    {
        unsafe { process_block_neon(src, dst) }
    }

    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        process_block_scalar(src, dst)
    }
}

#[inline]
fn is_ws(c: u8) -> bool {
    matches!(c, b' ' | b'\n' | b'\r' | b'\t')
}

// ============================================================================
//  标量回退路径
// ============================================================================
fn count_shrink_scalar(input: &[u8]) -> usize {
    let mut shrink = 0usize;
    let mut pending_ws = 0usize;
    let mut i = 0usize;
    let len = input.len();
    while i < len {
        let c = input[i];
        if is_ws(c) {
            pending_ws += 1;
            i += 1;
            continue;
        }
        if c == b'\\' && i + 1 < len {
            let d = input[i + 1];
            // 开括号：\( 或 \[ —— 消耗自身 + 后续空白
            if d == b'(' || d == b'[' {
                pending_ws = 0;
                if d == b'(' {
                    shrink += 1; // \( -> $ 缩短 1
                }
                i += 2;
                while i < len && is_ws(input[i]) {
                    shrink += 1;
                    i += 1;
                }
                continue;
            }
            // 闭括号：\) 或 \] —— 吃掉前面 pending 空白
            if d == b')' || d == b']' {
                if d == b')' {
                    shrink += 1; // \) -> $ 缩短 1
                }
                shrink += pending_ws;
                pending_ws = 0;
                i += 2;
                continue;
            }
        }
        pending_ws = 0;
        i += 1;
    }
    shrink
}

fn process_block_scalar(src: &[u8], dst: &mut [u8]) -> usize {
    let len = src.len();
    let mut p = 0usize;
    let mut w = 0usize;
    while p < len {
        if src[p] == b'\\' && p + 1 < len {
            let d = src[p + 1];
            if d == b'(' || d == b'[' {
                if d == b'(' {
                    dst[w] = b'$';
                    w += 1;
                } else {
                    dst[w] = b'$';
                    dst[w + 1] = b'$';
                    w += 2;
                }
                p += 2;
                while p < len && is_ws(src[p]) {
                    p += 1;
                }
                continue;
            }
            if d == b')' || d == b']' {
                while w > 0 && is_ws(dst[w - 1]) {
                    w -= 1;
                }
                if d == b')' {
                    dst[w] = b'$';
                    w += 1;
                } else {
                    dst[w] = b'$';
                    dst[w + 1] = b'$';
                    w += 2;
                }
                p += 2;
                continue;
            }
        }
        dst[w] = src[p];
        w += 1;
        p += 1;
    }
    w
}

// ============================================================================
//  x86_64 / AVX2
// ============================================================================
#[cfg(target_arch = "x86_64")]
use std::arch::x86_64::*;

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn count_shrink_avx2(input: &[u8]) -> usize {
    let len = input.len();
    let base = input.as_ptr();
    let end = base.add(len);
    let mut p = base;

    let mut shrink = 0usize;
    let mut pending_ws = 0usize;

    let vbs = _mm256_set1_epi8(b'\\' as i8);
    let vsp = _mm256_set1_epi8(b' ' as i8);
    let vnl = _mm256_set1_epi8(b'\n' as i8);
    let vcr = _mm256_set1_epi8(b'\r' as i8);
    let vtb = _mm256_set1_epi8(b'\t' as i8);

    while p < end {
        if (end as usize - p as usize) >= 32 {
            let v = _mm256_loadu_si256(p as *const __m256i);
            let m_bs = _mm256_movemask_epi8(_mm256_cmpeq_epi8(v, vbs)) as u32;

            if m_bs == 0 {
                let m_ws = _mm256_movemask_epi8(_mm256_or_si256(
                    _mm256_or_si256(_mm256_cmpeq_epi8(v, vsp), _mm256_cmpeq_epi8(v, vnl)),
                    _mm256_or_si256(_mm256_cmpeq_epi8(v, vcr), _mm256_cmpeq_epi8(v, vtb)),
                )) as u32;
                if m_ws == u32::MAX {
                    pending_ws += 32;
                } else if m_ws == 0 {
                    pending_ws = 0;
                } else {
                    let m_nws = !m_ws;
                    let last = 31 - m_nws.leading_zeros() as usize;
                    pending_ws = 31 - last;
                }
                p = p.add(32);
                continue;
            }

            let first = m_bs.trailing_zeros() as usize;
            for i in 0..first {
                let c = *p.add(i);
                if c == b' ' || c == b'\n' || c == b'\r' || c == b'\t' {
                    pending_ws += 1;
                } else {
                    pending_ws = 0;
                }
            }
            p = p.add(first);
        }

        if *p == b'\\' && p.add(1) < end {
            let d = *p.add(1);
            if d == b'(' || d == b'[' {
                pending_ws = 0;
                if d == b'(' {
                    shrink += 1;
                }
                p = p.add(2);
                while p < end && is_ws(*p) {
                    shrink += 1;
                    p = p.add(1);
                }
                continue;
            }
            if d == b')' || d == b']' {
                if d == b')' {
                    shrink += 1;
                }
                shrink += pending_ws;
                pending_ws = 0;
                p = p.add(2);
                continue;
            }
        }

        let c = *p;
        if c == b' ' || c == b'\n' || c == b'\r' || c == b'\t' {
            pending_ws += 1;
        } else {
            pending_ws = 0;
        }
        p = p.add(1);
    }

    shrink
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn process_block_avx2(src: &[u8], dst: &mut [u8]) -> usize {
    let len = src.len();
    let sbase = src.as_ptr();
    let send = sbase.add(len);
    let dbase = dst.as_mut_ptr();
    let mut p = sbase;
    let mut w = dbase;

    let vbs = _mm256_set1_epi8(b'\\' as i8);

    while p < send {
        if (send as usize - p as usize) >= 32 {
            let v = _mm256_loadu_si256(p as *const __m256i);
            let mask = _mm256_movemask_epi8(_mm256_cmpeq_epi8(v, vbs)) as u32;

            if mask == 0 {
                _mm256_storeu_si256(w as *mut __m256i, v);
                p = p.add(32);
                w = w.add(32);
                continue;
            }

            let first = mask.trailing_zeros() as usize;
            if first > 0 {
                std::ptr::copy_nonoverlapping(p, w, first);
                p = p.add(first);
                w = w.add(first);
            }
        }

        if *p == b'\\' && p.add(1) < send {
            let d = *p.add(1);
            if d == b'(' || d == b'[' {
                if d == b'(' {
                    *w = b'$';
                    w = w.add(1);
                } else {
                    *w = b'$';
                    *w.add(1) = b'$';
                    w = w.add(2);
                }
                p = p.add(2);
                while p < send && is_ws(*p) {
                    p = p.add(1);
                }
                continue;
            }
            if d == b')' || d == b']' {
                while w > dbase && is_ws(*w.sub(1)) {
                    w = w.sub(1);
                }
                if d == b')' {
                    *w = b'$';
                    w = w.add(1);
                } else {
                    *w = b'$';
                    *w.add(1) = b'$';
                    w = w.add(2);
                }
                p = p.add(2);
                continue;
            }
        }

        *w = *p;
        w = w.add(1);
        p = p.add(1);
    }

    w.offset_from(dbase) as usize
}

// ============================================================================
//  aarch64 / NEON
// ============================================================================
#[cfg(target_arch = "aarch64")]
use std::arch::aarch64::*;

#[cfg(target_arch = "aarch64")]
#[inline]
unsafe fn first_bs_neon(cmp: uint8x16_t) -> Option<usize> {
    let lo = vgetq_lane_u64(vreinterpretq_u64_u8(cmp), 0);
    let hi = vgetq_lane_u64(vreinterpretq_u64_u8(cmp), 1);
    if lo != 0 {
        Some((lo.trailing_zeros() / 8) as usize)
    } else if hi != 0 {
        Some(8 + (hi.trailing_zeros() / 8) as usize)
    } else {
        None
    }
}

#[cfg(target_arch = "aarch64")]
unsafe fn count_shrink_neon(input: &[u8]) -> usize {
    let len = input.len();
    let base = input.as_ptr();
    let end = base.add(len);
    let mut p = base;

    let mut shrink = 0usize;
    let mut pending_ws = 0usize;

    let vbs = vdupq_n_u8(b'\\');
    let vsp = vdupq_n_u8(b' ');
    let vnl = vdupq_n_u8(b'\n');
    let vcr = vdupq_n_u8(b'\r');
    let vtb = vdupq_n_u8(b'\t');

    while p < end {
        if (end as usize - p as usize) >= 16 {
            let v = vld1q_u8(p);
            let cmp_bs = vceqq_u8(v, vbs);
            match first_bs_neon(cmp_bs) {
                None => {
                    let cmp_ws = vorrq_u8(
                        vorrq_u8(vceqq_u8(v, vsp), vceqq_u8(v, vnl)),
                        vorrq_u8(vceqq_u8(v, vcr), vceqq_u8(v, vtb)),
                    );
                    let lo = vgetq_lane_u64(vreinterpretq_u64_u8(cmp_ws), 0);
                    let hi = vgetq_lane_u64(vreinterpretq_u64_u8(cmp_ws), 1);
                    let all_ws = lo == u64::MAX && hi == u64::MAX;
                    let no_ws = lo == 0 && hi == 0;
                    if all_ws {
                        pending_ws += 16;
                    } else if no_ws {
                        pending_ws = 0;
                    } else {
                        let mut last_nws = 0usize;
                        for i in 0..16 {
                            if !is_ws(*p.add(i)) {
                                last_nws = i + 1;
                            }
                        }
                        pending_ws = 16 - last_nws;
                    }
                    p = p.add(16);
                    continue;
                }
                Some(first) => {
                    for i in 0..first {
                        let c = *p.add(i);
                        if c == b' ' || c == b'\n' || c == b'\r' || c == b'\t' {
                            pending_ws += 1;
                        } else {
                            pending_ws = 0;
                        }
                    }
                    p = p.add(first);
                }
            }
        }

        if *p == b'\\' && p.add(1) < end {
            let d = *p.add(1);
            if d == b'(' || d == b'[' {
                pending_ws = 0;
                if d == b'(' {
                    shrink += 1;
                }
                p = p.add(2);
                while p < end && is_ws(*p) {
                    shrink += 1;
                    p = p.add(1);
                }
                continue;
            }
            if d == b')' || d == b']' {
                if d == b')' {
                    shrink += 1;
                }
                shrink += pending_ws;
                pending_ws = 0;
                p = p.add(2);
                continue;
            }
        }

        let c = *p;
        if c == b' ' || c == b'\n' || c == b'\r' || c == b'\t' {
            pending_ws += 1;
        } else {
            pending_ws = 0;
        }
        p = p.add(1);
    }

    shrink
}

#[cfg(target_arch = "aarch64")]
unsafe fn process_block_neon(src: &[u8], dst: &mut [u8]) -> usize {
    let len = src.len();
    let sbase = src.as_ptr();
    let send = sbase.add(len);
    let dbase = dst.as_mut_ptr();
    let mut p = sbase;
    let mut w = dbase;

    let vbs = vdupq_n_u8(b'\\');

    while p < send {
        if (send as usize - p as usize) >= 16 {
            let v = vld1q_u8(p);
            let cmp_bs = vceqq_u8(v, vbs);
            match first_bs_neon(cmp_bs) {
                None => {
                    vst1q_u8(w, v);
                    p = p.add(16);
                    w = w.add(16);
                    continue;
                }
                Some(first) => {
                    if first > 0 {
                        std::ptr::copy_nonoverlapping(p, w, first);
                        p = p.add(first);
                        w = w.add(first);
                    }
                }
            }
        }

        if *p == b'\\' && p.add(1) < send {
            let d = *p.add(1);
            if d == b'(' || d == b'[' {
                if d == b'(' {
                    *w = b'$';
                    w = w.add(1);
                } else {
                    *w = b'$';
                    *w.add(1) = b'$';
                    w = w.add(2);
                }
                p = p.add(2);
                while p < send && is_ws(*p) {
                    p = p.add(1);
                }
                continue;
            }
            if d == b')' || d == b']' {
                while w > dbase && is_ws(*w.sub(1)) {
                    w = w.sub(1);
                }
                if d == b')' {
                    *w = b'$';
                    w = w.add(1);
                } else {
                    *w = b'$';
                    *w.add(1) = b'$';
                    w = w.add(2);
                }
                p = p.add(2);
                continue;
            }
        }

        *w = *p;
        w = w.add(1);
        p = p.add(1);
    }

    w.offset_from(dbase) as usize
}