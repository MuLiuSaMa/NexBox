use ringbuf::traits::{Observer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};

/// 环形缓冲时长：2 秒。太短会被调度抖动打断，太长会让暂停/seek 的响应变钝。
const RING_SECONDS: usize = 2;

pub struct RingPair {
    pub prod: HeapProd<f32>,
    pub cons: HeapCons<f32>,
}

pub fn new_ring(sample_rate: u32, channels: usize) -> RingPair {
    let capacity = (sample_rate as usize * channels.max(1) * RING_SECONDS).next_power_of_two();
    let (prod, cons) = HeapRb::<f32>::new(capacity).split();
    RingPair { prod, cons }
}

/// 可写样本数（交错样本计）。
pub fn free_samples(prod: &HeapProd<f32>) -> usize {
    prod.vacant_len()
}
