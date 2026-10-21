//! Original packet-pointer permutation: 45eb70/45ecd0/45ed30 followed by
//! 40f330's reverse traversal. The caller retains packet admission order.
//!
//! This is deliberately not Rust's stable or unstable sort. Equal keys take
//! the original shortsort swaps or midpoint-pivot partition path. No packet,
//! resource, base clock or random state is created here.

use super::composition::compare_orders;
use core::cmp::Ordering;

///Sort one admitted pointer-array equivalent in its actual draw order.
///The original array elements are four-byte pointers, so partition-size
///comparisons use four-byte distances even though Rust moves owned commands.
pub(super) fn draw_order<T>(packets: &mut [T], order: impl Fn(&T) -> u32) {
    if packets.len() < 2 {
        return;
    }
    let mut pending = Vec::new();
    let (mut low, mut high) = (0, packets.len() - 1);
    loop {
        if high - low < 8 {
            //45ecd0 picks the FIRST strict maximum and swaps it to the
            //current high slot, even when all keys compare equal.
            shortsort(packets, low, high, &order);
        } else {
            let middle = low + (high - low).div_ceil(2);
            packets.swap(middle, low);
            let (mut left, mut right) = (low, high + 1);
            loop {
                left += 1;
                while left <= high
                    && compare_orders(order(&packets[left]), order(&packets[low]))
                        != Ordering::Greater
                {
                    left += 1;
                }
                right -= 1;
                while right > low
                    && compare_orders(order(&packets[right]), order(&packets[low]))
                        != Ordering::Less
                {
                    right -= 1;
                }
                if right < left {
                    break;
                }
                packets.swap(left, right);
            }
            packets.swap(right, low);
            //45ec58 compares (right-low)*4-1 with (high-left)*4 as
            //SIGNED byte distances. left may be high+1 after its scan.
            let left_bytes = ((right - low) as i64) * 4 - 1;
            let right_bytes = (high as i64 - left as i64) * 4;
            if left_bytes >= right_bytes {
                if low + 1 < right {
                    pending.push((low, right - 1));
                }
                if left < high {
                    low = left;
                    continue;
                }
            } else {
                if left < high {
                    pending.push((left, high));
                }
                if low + 1 < right {
                    high = right - 1;
                    continue;
                }
            }
        }
        let Some((next_low, next_high)) = pending.pop() else {
            break;
        };
        low = next_low;
        high = next_high;
    }
    //40f330 visits the sorted pointer array from its LAST element to first.
    packets.reverse();
}

fn shortsort<T>(packets: &mut [T], low: usize, mut high: usize, order: &impl Fn(&T) -> u32) {
    while high > low {
        let mut maximum = low;
        for current in low + 1..=high {
            if compare_orders(order(&packets[current]), order(&packets[maximum]))
                == Ordering::Greater
            {
                maximum = current;
            }
        }
        packets.swap(maximum, high);
        high -= 1;
    }
}
